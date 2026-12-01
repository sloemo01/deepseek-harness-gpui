
{
  const form = document.getElementById("token-form");
  const input = document.getElementById("token");
  const submit = document.getElementById("token-submit");
  const error = document.getElementById("token-error");
  const clean = new URL("./", location.href);
  history.replaceState(null, "", clean);
  input.placeholder = `${clean.href}?token=xxx`;
  submit.disabled = false;
  const tokenPattern = /^[A-Za-z0-9_-]{43}$/;
  const invalid = "This login token is invalid or expired. Paste a current token and try again.";
  const failed = "Sign-in could not be confirmed. Try again or contact the Host operator.";
  const markInvalid = () => {
    input.setAttribute("aria-invalid", "true");
    error.textContent = invalid;
  };
  input.addEventListener("input", () => {
    input.removeAttribute("aria-invalid");
    error.textContent = "";
  });
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    if (submit.disabled) return;
    let token = input.value.trim();
    if (!tokenPattern.test(token)) {
      const values = URL.canParse(token) ? new URL(token).searchParams.getAll("token") : [];
      token = values.length === 1 ? values[0] : "";
    }
    if (!tokenPattern.test(token)) {
      markInvalid();
      return;
    }
    const target = new URL(form.action);
    target.searchParams.set("token", token);
    submit.disabled = true;
    submit.textContent = "Signing in…";
    form.setAttribute("aria-busy", "true");
    error.textContent = "";
    input.removeAttribute("aria-invalid");
    try {
      const response = await fetch(target, { credentials: "same-origin", cache: "no-store" });
      if (response.status === 200) location.replace(clean);
      else if (response.status === 401) markInvalid();
      else error.textContent = failed;
    } catch (_networkError) {
      error.textContent = failed;
    } finally {
      submit.disabled = false;
      submit.textContent = "Continue";
      form.removeAttribute("aria-busy");
    }
  });
}
