// Use the installed CLI's Google OAuth generator directly. No agent loop,
// workspace loader, extensions, MCP, file references or function execution.
import {createRequire} from "node:module";
import {pathToFileURL} from "node:url";
import {homedir} from "node:os";
import {access} from "node:fs/promises";
import {join} from "node:path";
const write = process.stdout.write.bind(process.stdout);
process.stdout.write = process.stderr.write = () => true;
try {
  const resolve = createRequire(process.argv[1]).resolve;
  const core = await import(pathToFileURL(resolve("@google/gemini-cli-core")));
  const authType = core.AuthType.LOGIN_WITH_GOOGLE;
  const model = core.DEFAULT_GEMINI_MODEL;
  if (!model || !authType || typeof core.createContentGenerator !== "function") throw Error();
  const cache = join(homedir(), ".gemini", "oauth_creds.json");
  const action = process.argv[2];
  if (action === "logout") {
    await core.clearCachedCredentialFile();
    await access(cache).then(() => { throw Error(); }, e => { if (e.code !== "ENOENT") throw e; });
    process.exit(0);
  }
  if (action !== "login") await access(cache);
  const sessionId = crypto.randomUUID();
  const config = new core.Config({sessionId, targetDir:process.cwd(), model,
    noBrowser:action !== "login", acpMode:action === "login", interactive:false,
    coreTools:[], mcpServers:{}, usageStatisticsEnabled:false});
  if (action === "login" || action === "check") {
    await core.getOauthClient(authType, config);
    await access(cache);
    if (action === "login") process.exit(0);
    write("ready");
  } else {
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
