# TanStack Start integration

TanStack Start modules are isomorphic unless an explicit boundary says otherwise. Choose one data-execution model before wiring Effect Atom.

## Client-only atom data

Use this when identity or other dependencies require browser globals.

1. Mount one `RegistryProvider` around the application subtree whose client navigations should share cache state.
2. Put browser-dependent atom consumers behind `ClientOnly`.
3. Keep the runtime, `AtomHttpApi.Service`, query families, and mutations as client module singletons.
4. Render a useful server fallback and accept that API fetching begins after hydration.

```tsx
import { RegistryProvider } from "@effect/atom-react";
import { ClientOnly, Outlet } from "@tanstack/react-router";

export function Root() {
  return (
    <RegistryProvider defaultIdleTTL={60_000}>
      <ClientOnly fallback={<AppSkeleton />}>
        <Outlet />
      </ClientOnly>
    </RegistryProvider>
  );
}
```

Read `localStorage`, `window`, and `document` inside browser-only execution. Route modules can still be imported on the server.

## SSR or loader-owned data

Prefer TanStack loaders or server functions when they already own SSR data. Pass loader data into the client state graph or keep the query loader-owned; avoid maintaining two independent server caches for the same request.

When atoms own SSR data, create a registry per request and supply that request’s identity and layers there. Module-scoped client definitions can use the default registry-scoped factory. Give decoded queries deterministic `serializationKey` values and await the ones the page needs before calling `Hydration.dehydrate(registry)`. Only serialize values intended for the browser.

In the browser, keep one `RegistryProvider` and pass the server state to `<HydrationBoundary state={state}>` around the consumers. New identities hydrate during render and updates to existing ones apply after commit. With query-level `staleTime`, a fresh hydrated success satisfies the first read.

## Revalidate on focus

In 4.2, `Atom.windowFocusSignal` returns zero on the server and listens for the document becoming visible in the browser. To enable focus refresh, pass both `focusSignal: Atom.windowFocusSignal` and `revalidateOnFocus` to `Atom.swr`. `revalidateOnFocus: true` respects `staleTime`. Use `"always"` to force a request on each focus signal.

## Separate API development

When TanStack Start and the Effect API run as separate local processes, proxy a stable prefix and WebSocket upgrades through the app dev server:

```ts
export default defineConfig({
  plugins: [tanstackStart(), react()],
  server: {
    proxy: {
      "/api": {
        target: "http://127.0.0.1:8787",
        changeOrigin: true,
        ws: true,
      },
    },
  },
});
```

Keep the client base URL aligned with proxy and production routing. If credentials cross origins, configure CORS and cookie/header behavior at the API edge and test the deployed topology, not only the same-origin development path.
