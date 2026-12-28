// Deletes conversations of Claude Code through Anthropic's Agent SDK. The
// arguments are the path of the SDK and Claude Code's ids of the conversations.
import { pathToFileURL } from "node:url";

const [sdk, ...conversations] = process.argv.slice(1);
const { deleteSession } = await import(pathToFileURL(sdk).href);
for (const conversation of conversations) {
  try {
    await deleteSession(conversation);
  } catch (error) {
    // Claude Code deletes old conversations itself.
    if (/ not found in /.test(error.message)) continue;
    console.error(`${conversation}: ${error.message}`);
    process.exitCode = 1;
  }
}
