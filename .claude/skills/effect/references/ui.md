# Effect UI

Effect 4.2 ships the component runtime in `effect/ui`, the DOM renderer in `effect/ui/html`, and accessible headless controls in `effect/ui/kit`. Enable TypeScript’s `strict` and `exactOptionalPropertyTypes` for component inference. The UI APIs have unstable status. The walkthrough illustrates the model. Use the installed `node_modules/effect/ai-docs/src/90_ui/01_basics/LLMS.md` for version-matched examples. [Interactive walkthrough](https://ui.effect.website/)

## Follow an interaction

A view dispatches a message. The matching pure update handler changes the component’s model, emits an event to its parent, or returns a command for the runtime to execute. Declare the inputs and messages with schemas so the compiler checks the path from the DOM event to the handler.

```ts
import { Effect, Layer, Schema } from "effect";
import { UiSchema } from "effect/ui";
import { BrowserHost, Html } from "effect/ui/html";

const Messages = UiSchema.TaggedEnum({ ToggledDetails: {} });

const Details = Html.component({
  name: "Details",
  model: Schema.Struct({ expanded: Schema.Boolean }),
  message: Messages,
}).make({
  init: () => ({ expanded: false }),
  update: {
    ToggledDetails: ($) => $.evolve({ expanded: (value) => !value }),
  },
  view: (h, model) => h.div(
    h.button.attrs({ "aria-expanded": model.expanded ? "true" : "false" })
      .on("click", Messages.ToggledDetails()).children("Details"),
    model.expanded && h.p("Project details"),
  ),
});

export const mountDetails = (root: HTMLElement) =>
  BrowserHost.mount(Details, {}, root).pipe(Layer.launch, Effect.runFork);
```

For a save, have the handler issue a `Command.Service` with `$.run`. Its layer calls the domain service or typed HTTP client and maps its outcome to messages the component handles. Issue the command from an instance that will stay mounted until completion. Use a subscription for ongoing input such as window events, and a mount for work tied to a particular DOM node.

## Choose the owner of each value

| Value | Owner and access |
| --- | --- |
| An input controlled by the parent | Read the prop and emit a typed event when the user requests a change. |
| A draft or expanded state | Store it in the component model. Descendants can use `shares` and `reads` when one component owns the value for a subtree. |
| Data loaded from an API | Define a `Query.Service`, declare it in the component’s `queries` with arguments derived from props or model, and render its `AsyncResult` from `h.queries`. Use a shared `Query.Tag` in the query’s `tags` and a write command’s `invalidates` to refresh affected results. |
| State already owned by an Effect Atom or used outside the UI tree | Expose it with `UiAtom.share`, or `UiAtom.family` for keyed state. Declare it in `reads` and issue its write command from `update`. Supply the same `AtomRegistry` to the host and any external readers or writers. |

For SSR, render with the server host and adopt its DOM, models, and query results with `HtmlHydrate.hydrate` in the browser. Under the installed guide’s `90_ui` directory, see `04_data` for queries and writes, `05_state/60_sharing-atoms.ts` for the registry bridge, or `09_server` for request handling and hydration. For an existing test suite, `10_testing` shows how to drive an update with a Story, inspect a view with a Scene, or exercise the mounted tree with a Play.
