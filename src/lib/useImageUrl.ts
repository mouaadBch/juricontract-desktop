import { useEffect, useState } from "react";

/** Loads an image when `load` is set, and frees it when the component goes away or `key` changes. */
export function useImageUrl(load: (() => Promise<string>) | null, key: string) {
  const [state, setState] = useState<{ url: string | null; failed: boolean }>({ url: null, failed: false });
  const wanted = load !== null;

  useEffect(() => {
    if (!load) return;
    let mounted = true;
    let loaded: string | null = null;
    load()
      .then((url) => {
        if (!mounted) return URL.revokeObjectURL(url);
        loaded = url;
        setState({ url, failed: false });
      })
      .catch(() => mounted && setState({ url: null, failed: true }));
    return () => {
      mounted = false;
      if (loaded) URL.revokeObjectURL(loaded);
      setState({ url: null, failed: false });
    };
    // `load` is a new function at each render; `key` says when the image really changes.
  }, [key, wanted]);

  return state;
}
