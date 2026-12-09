import unittest

from session_parity.redaction import RedactionPolicy, redact_value


class RedactionTests(unittest.TestCase):
    def test_sensitive_keys_are_redacted_recursively(self):
        value = {
            "transport": {"headers": {"cookie": "session=secret", "authorization": "Bearer abcdefghi"}},
            "nested": {"apiKey": "key", "tokenValue": "token"},
        }
        redacted = redact_value(value)
        self.assertEqual(redacted["transport"]["headers"]["cookie"], "<redacted:cookie>")
        self.assertEqual(redacted["transport"]["headers"]["authorization"], "<redacted:authorization>")
        self.assertEqual(redacted["nested"]["apiKey"], "<redacted:apikey>")
        self.assertEqual(redacted["nested"]["tokenValue"], "<redacted:tokenvalue>")

    def test_string_secrets_are_redacted_without_redacting_event_data_key(self):
        value = {
            "message": "Bearer abcdefghi token=secret-value",
            "event": {"data": {"text": "ordinary session text"}},
        }
        redacted = redact_value(value)
        self.assertNotIn("abcdefghi", redacted["message"])
        self.assertNotIn("secret-value", redacted["message"])
        self.assertEqual(redacted["event"]["data"]["text"], "ordinary session text")

    def test_jwt_and_paths_are_redacted(self):
        policy = RedactionPolicy([("/Users/devin/private-home", "<path:home>")])
        text = "/Users/devin/private-home/token eyJabcdefghi.eyJbbbbbbb.cccccccc"
        redacted = redact_value(text, policy)
        self.assertIn("<path:home>", redacted)
        self.assertIn("<redacted:jwt>", redacted)
        self.assertNotIn("private-home/token", redacted)


if __name__ == "__main__":
    unittest.main()
