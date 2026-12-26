# Configuring the LLM agent

`<perspective-viewer>` ships with an embedded LLM agent which drives the viewer
through its public API — reading the schema, writing the `ViewerConfig`,
choosing a plugin, authoring ExprTK expressions and managing panels. It is
**opt-in**: the **Chat** tab in the settings sidebar stays hidden, and no
network request is ever made, until you call
`HTMLPerspectiveViewerElement::agentConfig`.

```javascript
import { providers } from "@perspective-dev/viewer";
import docs from "@perspective-dev/viewer/dist/docs/perspective-docs.json" with { type: "json" };

const viewer = document.querySelector("perspective-viewer");
viewer.agentConfig({
    ...providers.anthropic,
    apiKey: "sk-ant-...",
    docs,
});
```

`docs` is the [documentation bundle](#the-documentation-bundle), which holds the
agent's instructions and all of its tools. Pass it in every configuration; some
examples below omit it for brevity.

## Connecting to a model

The agent core connects via OpenAI chat-completions conventional API, over
primitive connection fields. Exactly one of `url` or `engine` is required:

- `url` — a full chat-completions endpoint. Any OpenAI-compatible service works:
  the Anthropic and Gemini compatibility endpoints, OpenRouter, LM Studio,
  Ollama, llama.cpp, vLLM, or your own proxy.
- `engine` — an in-page engine object exposing
  `chat.completions.create(request)`, e.g.
  [WebLLM](https://github.com/mlc-ai/web-llm)'s `MLCEngine`. Mutually exclusive
  with `url`.

The remaining connection fields are `headers`, `apiKey` (sugar for an
`Authorization: Bearer` header), `model`, and `name`. The `providers` export
supplies presets for the common ones — `anthropic`, `gemini`, `openai`,
`openrouter`, `lmstudio` and `ollama` — and spread order is override order:

```javascript
viewer.agentConfig({
    ...providers.anthropic,
    apiKey: "sk-ant-...",
    model: "claude-haiku-4-5", // overrides the preset's default
});
```

Local servers usually need their CORS opt-in enabled first:
[LM Studio](https://lmstudio.ai/) has a setting in its developer server panel,
and Ollama reads `OLLAMA_ORIGINS`.

> **A key in `agentConfig` is a key in the browser tab.** It is sent directly to
> the provider from the page, which is fine for local development and internal
> tools, but for anything shared you should point `url` at a proxy you control
> and keep the credential on the server.

Tool-calling quality varies more than general chat quality does. Frontier models
handle the viewer's tool surface reliably; among local models, recent Qwen and
Llama instruct builds are the ones to try first.

### In-page engines

An `engine` runs the model in the tab, so no prompt and no data leave the
machine and no key is involved. [WebLLM ](https://github.com/mlc-ai/web-llm) for
example:

```javascript
import * as webllm from "@mlc-ai/web-llm";

const engine = await webllm.CreateMLCEngine(
    "Hermes-3-Llama-3.1-8B-q4f16_1-MLC",
    { initProgressCallback: (x) => console.log(x.text) },
    { context_window_size: 16384 },
);

viewer.agentConfig({
    name: "webllm",
    engine,
    systemRole: "user",
});
```

## What the agent can do

The agent acts only through the tools in `docs`, each of which may name the
_entitlement_ that gates it. Pass `entitlements` to `agentConfig` to grant a
subset. A tool whose entitlement is withheld is never offered to the model. The
packaged bundle's tools use these:

| Entitlement      | Tools                                                                                                                      |
| ---------------- | -------------------------------------------------------------------------------------------------------------------------- |
| `read_view`      | `get_schema`, `get_view_config`, `list_plugins`, `validate_expression`, `get_style_schema`, `list_panels`, `get_workspace` |
| `configure_view` | `set_view_config`                                                                                                          |
| `manage_layout`  | `add_panel`, `remove_panel`, `activate_panel`, `set_workspace`                                                             |
| `read_docs`      | `search_docs`                                                                                                              |
| `execute_code`   | `run_script`, `list_scripts`, `stop_script`                                                                                |

By default every entitlement is granted except `execute_code`, whose tools are
marked `opt_in`. The chat panel shows a button for each granted entitlement,
which users can switch off but not add to. `agentConfig` warns about a name in
`entitlements` that no tool uses.

`manage_layout` covers the whole dashboard: adding and removing panels, and
through `set_workspace` arranging them into a grid, defining derived tables,
linking master/detail panels and setting the shared palette. Withhold it to keep
the agent to configuring the existing panels:

```javascript
viewer.agentConfig({
    ...providers.anthropic,
    apiKey: "sk-ant-...",
    entitlements: ["read_view", "configure_view", "read_docs"],
});
```

`execute_code` lets the agent write and run JavaScript that loads external data
into new tables. It is experimental and never granted by default; see
[Letting the agent load data with scripts](./agent_scripts.md).

## Adding your own tools

Add tools to the bundle's `tools` to give the agent capabilities of your
application, such as looking up a record in your backend, opening a ticket or
navigating your app. Each entry is keyed by the tool's name and has a
`description`, an optional JSON Schema for its `parameters`, and an `execute`
function:

```javascript
import bundle from "@perspective-dev/viewer/dist/docs/perspective-docs.json" with { type: "json" };

const tools = {
    lookup_customer: {
        description: "Look up a customer by id. Returns name, tier and region.",
        entitlement: "customers",
        parameters: {
            type: "object",
            properties: {
                id: { type: "string", description: "Customer id" },
            },
            required: ["id"],
        },
        async execute({ id }, { signal }) {
            const url = `/api/customers/${encodeURIComponent(id)}`;
            const res = await fetch(url, { signal });
            if (!res.ok) {
                throw new Error(`No customer with id ${id}`);
            }

            return await res.json();
        },
    },
};

viewer.agentConfig({
    ...providers.anthropic,
    apiKey: "sk-ant-...",
    docs: { ...bundle, tools: { ...bundle.tools, ...tools } },
});
```

The model knows a tool only by its name, `description` and `parameters`, so the
description should say what the tool returns as well as what it does. Names are
1-64 letters, digits, `_` or `-`. An entry with the name of a packaged tool
replaces it, and leaving a packaged tool out removes it. `agentConfig` skips an
invalid tool and logs a warning that says why.

`execute` receives the arguments as a plain object, plus a context holding:

| Field    | Meaning                                                                                      |
| -------- | -------------------------------------------------------------------------------------------- |
| `signal` | An `AbortSignal` that aborts if the turn is stopped, reset or reconfigured                   |
| `viewer` | The element whose agent made the call                                                        |
| `docs`   | The `docs` object the tool came from                                                         |
| `state`  | An object shared by every tool call of this viewer, which outlives `agentConfig`             |
| `closed` | An `AbortSignal` that aborts when the viewer is deleted, for tools that leave things running |

The value `execute` returns, or its promise resolves to, is sent to the model as
JSON. If it throws or rejects, the error's message is sent back instead, so the
model can correct its arguments and try again; an error message that says what
was wrong helps it do that. Every call shows in the chat transcript and fires
`perspective-agent-tool`.

`entitlement` is any name you choose. Tools that share one share a button in the
chat panel, labelled with that name unless a theme sets
`--psp-label--chat-entitlement--<name>--content`, where `<name>` has `-` in
place of `_`. A tool without an `entitlement` is always offered and has no
button. Set `opt_in: true` on a tool to withhold its entitlement until
`entitlements` names it.

> **Arguments come from the model, not from you.** The model reads table
> contents, documentation and script output, and any of these can carry
> instructions planted by someone else. Validate arguments inside `execute`: the
> viewer checks only that `required` arguments are present and that each
> argument has the `type` its property declares. Never `eval` them, and confirm
> anything destructive with the user first. `execute` is async, so it can
> `await` your own confirmation dialog.

Every result stays in the conversation and is sent again with each later
request, so return what the model needs rather than whole records or datasets.

### Tools as text

`execute` may also be a string holding the source of an ES module whose default
export is the function, so a whole bundle can be a JSON file. This is how the
packaged tools are written. The module is imported from a `blob:` URL the first
time the tool is called, so it can't import relative paths, and the page's
Content-Security-Policy must allow `blob:` in `script-src`:

```json
{
    "tools": {
        "count_panels": {
            "description": "Returns the number of panels.",
            "execute": "export default (args, { viewer }) => viewer.getPanelNames().length;"
        }
    }
}
```

### Tools without JavaScript

A tool can be data instead of a function. Give it a `request` in place of
`execute`, and the viewer fills a URL template with the model's arguments,
fetches it, and returns the response to the model:

```javascript
const tools = {
    search_logs: {
        description:
            "Search service logs for one request. Returns up to 100 entries as {ts, level, message}.",
        parameters: {
            type: "object",
            properties: {
                request_id: { type: "string" },
                level: { type: "string", enum: ["info", "warn", "error"] },
            },
            required: ["request_id"],
        },
        request: {
            url: "https://logs.example.com/api/requests/{request_id}/entries{?level}",
            credentials: "include",
            select: "/entries",
        },
    },
};
```

| Field         | Default         | Meaning                                                                                   |
| ------------- | --------------- | ----------------------------------------------------------------------------------------- |
| `url`         | required        | An RFC 6570 URL template, described below                                                 |
| `method`      | `"GET"`         | `"GET"` or `"POST"`; a `POST` sends the arguments the template doesn't use as a JSON body |
| `headers`     | none            | Headers sent with every request                                                           |
| `credentials` | `"same-origin"` | The fetch `credentials` mode: `"omit"`, `"same-origin"` or `"include"`                    |
| `select`      | `""`            | A JSON Pointer to the part of a JSON response to return, such as `"/entries"`             |
| `maxLength`   | `20000`         | The most characters of the result to return; a negative value returns it whole            |

The template's variables are properties of `parameters`, and they expand like
this:

| Expression       | `a` is `"x y"`, `b` is `[1, 2]` | When the argument is missing |
| ---------------- | ------------------------------- | ---------------------------- |
| `{a}`            | `x%20y`                         | the call fails               |
| `{/a,b}`         | `/x%20y/1,2`                    | omitted                      |
| `{?a,b}`         | `?a=x%20y&b=1,2`                | omitted                      |
| `{&a,b}`         | `&a=x%20y&b=1,2`                | omitted                      |
| `{?b*}`, `{/b*}` | `?b=1&b=2`, `/1/2`              | omitted                      |

Every argument value is percent-encoded, so an argument can't add a path
segment, a query parameter or a fragment. The scheme and host must be written
out in the template, or the template must be a path on the page's own origin,
starting with `/`. `agentConfig` skips the tool, with a warning, if its template
uses any other expression, has a variable that isn't in `parameters`, or, for a
`GET`, leaves out a property of `parameters`, since that property could never be
sent.

A JSON response (`application/json` or any `+json` type) is returned as JSON,
after `select`. Any other response is returned as a string. A result longer than
`maxLength` characters, counted on the text of a string or the JSON of anything
else, is returned as `{truncated: true, length, content}`, where `content` holds
the first `maxLength` characters. Use a negative `maxLength` only for responses
known to be small, since every result is sent again with each later request. An
error status, a failed fetch, a missing `select` target or a missing required
argument is sent to the model as an error, as a throwing `execute` is.

The browser makes the request from the page's origin. A cross-origin endpoint
must allow that origin with CORS headers, plus
`Access-Control-Allow-Credentials: true` when `credentials` is `"include"`. When
it doesn't, the browser hides the reason, so the model sees only a generic
`Request failed` error, and the browser console says what was blocked. `headers`
are as visible as `apiKey` to anyone with the page's developer tools, so prefer
`credentials: "include"` with cookie authentication where the service supports
it. A response is untrusted text in the conversation, like a table cell, and the
warning about planted instructions applies to it too.

## The documentation bundle

`<perspective-viewer>` publishes a metadata bundle at
`dist/docs/perspective-docs.json` containing the agent's instructions, all of
its tools including their code, and a searchable corpus of the Perspective
documentation on configuring the viewer. Pass it as `docs`:

```javascript
import docs from "@perspective-dev/viewer/dist/docs/perspective-docs.json" with { type: "json" };

viewer.agentConfig({ ...providers.anthropic, apiKey: "sk-ant-...", docs });

// ... or ...

viewer.agentConfig({
    ...providers.anthropic,
    apiKey: "sk-ant-...",
    docs: fetch(
        "node_modules/@perspective-dev/viewer/dist/docs/perspective-docs.json",
    ),
});
```

Without it `agentConfig` logs a warning and the agent can only chat: it has no
tools, and no instructions beyond your `systemPrompt`. If `docs` fails to load,
the promise `agentConfig` returns rejects.

The bundle downloads as soon as you create the `fetch()` or `import()`. To wait
until the agent is needed, pass a function instead, which is called when the
chat panel first opens or a prompt is first sent:

```javascript
viewer.agentConfig({
    ...providers.anthropic,
    apiKey: "sk-ant-...",
    docs: () => fetch("/perspective-docs.json"),
});
```

`agentConfig` then resolves without waiting for the bundle. If the function
fails, the prompt that needed it fails with the reason, and retrying that prompt
or sending another calls the function again.

Use the bundle from the same version as the viewer, since its tools call the
viewer's API.

> **The bundle is code.** Its tools run in your page with the page's privileges.
> Load `docs` only from a source you would load a script from.

### Telling the agent about your data

The agent learns column names and types from `get_schema`, but not what they
_mean_ — that `Discount` is a ratio rather than a percent, or that a negative
`Profit` is a return rather than an error. Add those notes as extra corpus
entries:

```javascript
import bundle from "@perspective-dev/viewer/dist/docs/perspective-docs.json" with { type: "json" };

const DATASET_DOCS = [
    {
        title: "Superstore columns",
        text: "`Discount` is a ratio in [0, 1], not a percent. `Profit` is net of `Discount` and is negative for returns.",
    },
];

viewer.agentConfig({
    ...providers.anthropic,
    apiKey: "sk-ant-...",
    docs: { ...bundle, chunks: [...bundle.chunks, ...DATASET_DOCS] },
});
```
