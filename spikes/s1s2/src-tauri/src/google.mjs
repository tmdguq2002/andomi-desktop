// Use the installed CLI's Google OAuth generator directly. No agent loop,
// workspace loader, extensions, MCP, file references or function execution.
import {createRequire} from "node:module";
import {pathToFileURL} from "node:url";
import {homedir} from "node:os";
import {access} from "node:fs/promises";
import {join} from "node:path";
const write = process.stdout.write.bind(process.stdout);
process.stdout.write = () => true;
try {
  const resolve = createRequire(process.argv[1]).resolve;
  const core = await import(pathToFileURL(resolve("@google/gemini-cli-core")));
  const authType = core.AuthType.LOGIN_WITH_GOOGLE;
  const model = core.DEFAULT_GEMINI_MODEL;
  if (!model || !authType || typeof core.createContentGenerator !== "function") throw Error();
  await access(join(homedir(), ".gemini", "oauth_creds.json"));
  if (process.argv[2] === "check") {
    write("ready");
  } else {
    const sessionId = crypto.randomUUID();
    const config = new core.Config({sessionId, targetDir:process.cwd(), model,
      coreTools:[], mcpServers:{}, usageStatisticsEnabled:false});
    const generator = await core.createContentGenerator({model,authType}, config, sessionId);
    let text = "";
    process.stdin.setEncoding("utf8");
    for await (const chunk of process.stdin) text += chunk;
    const result = await generator.generateContent({model, contents:[{role:"user", parts:[{text}]}],
      config:{tools:[]}}, sessionId);
    if (result.functionCalls?.length || !result.text?.trim()) throw Error();
    write(result.text);
  }
} catch { process.exitCode = 1; }
