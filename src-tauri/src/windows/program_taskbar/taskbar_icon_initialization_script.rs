pub(crate) fn taskbar_icon_initialization_script(
    fallback_icon: Option<&str>,
) -> Result<String, String> {
    let fallback_icon = serde_json::to_string(&fallback_icon)
        .map_err(|error| format!("Could not encode fallback application icon: {error}"))?;

    Ok(format!(
        r#"
(() => {{
  const fallbackIcon = {fallback_icon};
  let activeSource = null;
  let refreshTimer = 0;
  let refreshing = false;
  let refreshQueued = false;
  let queuedForce = false;
  let pageUnloading = false;
  let activePixels = null;

  const resolveUrl = (value, base) => {{
    try {{
      return new URL(value, base).href;
    }} catch {{
      return null;
    }}
  }};

  const sources = () => {{
    const declaredIcons = Array.from(document.querySelectorAll(
      'link[rel~="icon"], link[rel~="apple-touch-icon"], link[rel~="mask-icon"]'
    ))
      .map((link) => link.href)
      .filter(Boolean)
      .reverse();
    const candidates = [
      ...declaredIcons,
      resolveUrl("favicon.ico", document.baseURI),
      resolveUrl("/favicon.ico", window.location.href),
      fallbackIcon,
    ].filter(Boolean);
    return Array.from(new Set(candidates));
  }};

  const rasterize = async (source) => {{
    let imageSource = source;
    let objectUrl = null;
    const sourceUrl = new URL(source, window.location.href);
    if (sourceUrl.protocol === "http:" || sourceUrl.protocol === "https:") {{
      const response = await fetch(sourceUrl.href, {{ cache: "reload", mode: "cors" }});
      if (!response.ok) throw new Error(`Could not load favicon (${{response.status}})`);
      objectUrl = URL.createObjectURL(await response.blob());
      imageSource = objectUrl;
    }}

    const image = new Image();
    image.src = imageSource;
    try {{
      await image.decode();
      const canvas = document.createElement("canvas");
      canvas.width = 32;
      canvas.height = 32;
      const context = canvas.getContext("2d", {{ willReadFrequently: true }});
      if (!context || !image.naturalWidth || !image.naturalHeight) {{
        throw new Error("The favicon could not be rasterized");
      }}
      const scale = Math.min(32 / image.naturalWidth, 32 / image.naturalHeight);
      const width = Math.max(1, Math.round(image.naturalWidth * scale));
      const height = Math.max(1, Math.round(image.naturalHeight * scale));
      context.clearRect(0, 0, 32, 32);
      context.drawImage(image, (32 - width) / 2, (32 - height) / 2, width, height);
      return context.getImageData(0, 0, 32, 32).data;
    }} finally {{
      if (objectUrl) URL.revokeObjectURL(objectUrl);
    }}
  }};

  const refresh = async (force = false) => {{
    if (pageUnloading) return;
    if (refreshing) {{
      refreshQueued = true;
      queuedForce = queuedForce || force;
      return;
    }}
    refreshing = true;
    try {{
      for (const source of sources()) {{
        if (!force && source === activeSource) continue;
        let rgba;
        try {{
          rgba = await rasterize(source);
        }} catch {{
          continue;
        }}
        if (pageUnloading) return;
        if (activePixels && rgba.length === activePixels.length &&
            rgba.every((pixel, index) => pixel === activePixels[index])) {{
          activeSource = source;
          return;
        }}
        try {{
          await window.__TAURI__.core.invoke("set_program_taskbar_icon", {{
            rgba: Array.from(rgba),
            width: 32,
            height: 32,
          }});
          activeSource = source;
          activePixels = Array.from(rgba);
          return;
        }} catch (error) {{
          console.error("[window-taskbar] could not update the window icon:", error);
          return;
        }}
      }}
      if (!activeSource) {{
        console.error("[window-taskbar] no usable favicon or application-list icon was found");
      }}
    }} finally {{
      refreshing = false;
      if (refreshQueued) {{
        const forceQueued = queuedForce;
        refreshQueued = false;
        queuedForce = false;
        void refresh(forceQueued);
      }}
    }}
  }};

  const observeFavicons = () => {{
    void refresh();
    const pollTimer = window.setInterval(() => void refresh(true), 30000);
    const observer = new MutationObserver(() => {{
      window.clearTimeout(refreshTimer);
      refreshTimer = window.setTimeout(() => void refresh(true), 100);
    }});
    observer.observe(document.head || document.documentElement, {{
      subtree: true,
      childList: true,
      attributes: true,
      attributeFilter: ["href", "rel"],
    }});
    window.addEventListener("pagehide", () => {{
      pageUnloading = true;
      window.clearTimeout(refreshTimer);
      window.clearInterval(pollTimer);
      observer.disconnect();
    }}, {{ once: true }});
  }};

  if (document.readyState === "loading") {{
    document.addEventListener("DOMContentLoaded", observeFavicons, {{ once: true }});
  }} else {{
    observeFavicons();
  }}
}})();
"#
    ))
}
