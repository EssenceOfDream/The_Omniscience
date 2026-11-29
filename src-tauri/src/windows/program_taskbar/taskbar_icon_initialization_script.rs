pub(crate) fn taskbar_icon_initialization_script(
    label: &str,
    fallback_icon: Option<&str>,
) -> Result<String, String> {
    let label = serde_json::to_string(label)
        .map_err(|error| format!("Could not encode taskbar window label: {error}"))?;
    let fallback_icon = serde_json::to_string(&fallback_icon)
        .map_err(|error| format!("Could not encode fallback application icon: {error}"))?;

    Ok(format!(
        r#"
(() => {{
  const label = {label};
  const fallbackIcon = {fallback_icon};
  const failedSources = new Set();
  let activeSource = null;
  let refreshTimer = 0;
  let refreshing = false;
  let refreshQueued = false;

  const sources = () => {{
    const favicons = Array.from(document.querySelectorAll('link[rel~="icon"]'))
      .map((link) => link.href)
      .filter(Boolean)
      .reverse();
    favicons.push(new URL("/favicon.ico", window.location.href).href);
    if (fallbackIcon) favicons.push(fallbackIcon);
    return Array.from(new Set(favicons));
  }};

  const rasterize = (source) => new Promise((resolve, reject) => {{
    const image = new Image();
    image.crossOrigin = "anonymous";
    image.onload = () => {{
      try {{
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
        resolve(context.getImageData(0, 0, 32, 32).data);
      }} catch (error) {{
        reject(error);
      }}
    }};
    image.onerror = () => reject(new Error("Could not load favicon"));
    image.src = source;
  }});

  const refresh = async () => {{
    if (refreshing) {{
      refreshQueued = true;
      return;
    }}
    refreshing = true;
    try {{
      for (const source of sources()) {{
        if (source === activeSource || failedSources.has(source)) continue;
        let rgba;
        try {{
          rgba = await rasterize(source);
        }} catch {{
          failedSources.add(source);
          continue;
        }}
        try {{
          await window.__TAURI__.core.invoke("set_program_taskbar_icon", {{
            label,
            rgba: Array.from(rgba),
            width: 32,
            height: 32,
          }});
          activeSource = source;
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
        refreshQueued = false;
        void refresh();
      }}
    }}
  }};

  const observeFavicons = () => {{
    void refresh();
    const observer = new MutationObserver(() => {{
      window.clearTimeout(refreshTimer);
      refreshTimer = window.setTimeout(() => void refresh(), 100);
    }});
    observer.observe(document.head || document.documentElement, {{
      subtree: true,
      childList: true,
      attributes: true,
      attributeFilter: ["href", "rel"],
    }});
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
