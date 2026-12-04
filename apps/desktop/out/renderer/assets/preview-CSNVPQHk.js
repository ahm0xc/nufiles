import { a as formatSize, b as require_react, d as require_jsx_runtime, g as X, h as kindLabel, i as formatDate, l as fileIconUrl, n as isImageName, t as isVideoName, u as folderIconUrl, v as require_client, x as __toESM } from "./styles-Dk0upbJL.js";
// src/shared/preview.ts
var import_react = /* @__PURE__ */ __toESM(require_react());
var import_client = require_client();
var audioExtensions = /* @__PURE__ */ new Set([
	"mp3",
	"wav",
	"m4a",
	"aac",
	"flac",
	"ogg",
	"oga",
	"opus",
	"aiff",
	"aif",
	"wma"
]);
var textExtensions = /* @__PURE__ */ new Set([
	"txt",
	"text",
	"md",
	"mdx",
	"markdown",
	"json",
	"jsonc",
	"json5",
	"js",
	"mjs",
	"cjs",
	"jsx",
	"ts",
	"mts",
	"cts",
	"tsx",
	"css",
	"scss",
	"sass",
	"less",
	"html",
	"htm",
	"xml",
	"plist",
	"yml",
	"yaml",
	"toml",
	"ini",
	"conf",
	"cfg",
	"env",
	"sh",
	"bash",
	"zsh",
	"fish",
	"command",
	"py",
	"pyi",
	"rb",
	"go",
	"rs",
	"java",
	"kt",
	"kts",
	"swift",
	"c",
	"h",
	"cc",
	"cpp",
	"cxx",
	"hpp",
	"hh",
	"hxx",
	"cs",
	"php",
	"sql",
	"graphql",
	"gql",
	"vue",
	"svelte",
	"astro",
	"csv",
	"tsv",
	"log",
	"diff",
	"patch",
	"lock"
]);
var textFileNames = /* @__PURE__ */ new Set([
	"makefile",
	"dockerfile",
	"license",
	"licence",
	"copying",
	"readme",
	"changelog",
	"authors",
	"procfile",
	"gemfile",
	"rakefile",
	"podfile",
	"brewfile",
	".gitignore",
	".gitattributes",
	".gitmodules",
	".npmrc",
	".nvmrc",
	".env",
	".zshrc",
	".bashrc",
	".bash_profile",
	".profile"
]);
function extensionOf(name) {
	const dot = name.lastIndexOf(".");
	return dot > 0 ? name.slice(dot + 1).toLowerCase() : null;
}
function isAudioName(name) {
	const extension = extensionOf(name);
	return extension !== null && audioExtensions.has(extension);
}
function isPdfName(name) {
	return extensionOf(name) === "pdf";
}
function isTextName(name) {
	const lower = name.toLowerCase();
	if (textFileNames.has(lower)) return true;
	const extension = extensionOf(lower);
	return extension !== null && textExtensions.has(extension);
}
function previewKindOf(entry) {
	if (entry.kind === "directory") return "icon";
	const { name } = entry;
	if (isImageName(name)) return "image";
	if (isVideoName(name)) return "video";
	if (isAudioName(name)) return "audio";
	if (isPdfName(name)) return "pdf";
	if (isTextName(name)) return "text";
	return "icon";
}
/** The local file behind `path`, served by the main process over a custom scheme. */
function previewUrl(path) {
	return `nufiles-preview://file/?path=${encodeURIComponent(path)}`;
}
// src/renderer/src/quickLook.tsx
var import_jsx_runtime = require_jsx_runtime();
function TextPreview({ entry, onMeasure }) {
	const [text, setText] = (0, import_react.useState)({ phase: "loading" });
	(0, import_react.useEffect)(() => {
		let active = true;
		window.api.files.readText(entry.path).then((result) => {
			if (!active) return;
			setText(result.ok ? {
				phase: "ready",
				text: result.text,
				truncated: result.truncated
			} : {
				phase: "error",
				message: result.message
			});
		}).catch((error) => {
			if (active) setText({
				phase: "error",
				message: String(error)
			});
		});
		return () => {
			active = false;
		};
	}, [entry.path]);
	(0, import_react.useEffect)(() => {
		if (text.phase === "ready") onMeasure(760, 600);
	}, [text.phase, onMeasure]);
	if (text.phase === "loading") return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
		className: "text-[13px] text-muted-foreground",
		children: "Loading preview..."
	});
	if (text.phase === "error") return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(IconPreview, {
		entry,
		onMeasure
	});
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
		className: "flex h-full w-full flex-col",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("pre", {
			className: "min-h-0 flex-1 select-text overflow-auto whitespace-pre px-5 py-4 text-left font-mono text-[12px] leading-relaxed text-foreground selection:bg-primary/30",
			children: text.text
		}), text.truncated ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
			className: "shrink-0 border-t border-border px-5 py-2 text-[11px] text-muted-foreground",
			children: "Only the first 2 MB are shown."
		}) : null]
	});
}
function ImagePreview({ entry, onMeasure }) {
	const [failed, setFailed] = (0, import_react.useState)(false);
	if (failed) return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(IconPreview, {
		entry,
		onMeasure
	});
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("img", {
		src: previewUrl(entry.path),
		alt: entry.name,
		draggable: false,
		onLoad: (event) => onMeasure(event.currentTarget.naturalWidth, event.currentTarget.naturalHeight),
		onError: () => setFailed(true),
		className: "max-h-full max-w-full object-contain"
	});
}
function VideoPreview({ entry, onMeasure }) {
	const [failed, setFailed] = (0, import_react.useState)(false);
	if (failed) return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(IconPreview, {
		entry,
		onMeasure
	});
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("video", {
		src: previewUrl(entry.path),
		controls: true,
		autoPlay: true,
		onLoadedMetadata: (event) => onMeasure(event.currentTarget.videoWidth, event.currentTarget.videoHeight),
		onError: () => setFailed(true),
		className: "max-h-full max-w-full bg-black"
	}, entry.path);
}
function AudioPreview({ entry, onMeasure }) {
	const [failed, setFailed] = (0, import_react.useState)(false);
	(0, import_react.useEffect)(() => {
		if (!failed) onMeasure(440, 240);
	}, [failed, onMeasure]);
	if (failed) return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(IconPreview, {
		entry,
		onMeasure
	});
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
		className: "flex w-full max-w-sm flex-col items-center gap-6",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("img", {
				src: fileIconUrl(entry),
				alt: "",
				"aria-hidden": "true",
				className: "size-20",
				draggable: false
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
				className: "max-w-full truncate text-[14px] font-medium",
				children: entry.name
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("audio", {
				src: previewUrl(entry.path),
				controls: true,
				autoPlay: true,
				onError: () => setFailed(true),
				className: "w-full"
			}, entry.path)
		]
	});
}
function PdfPreview({ entry, onMeasure }) {
	const [failed, setFailed] = (0, import_react.useState)(false);
	(0, import_react.useEffect)(() => {
		onMeasure(8.5, 11, true);
	}, [onMeasure]);
	if (failed) return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(IconPreview, {
		entry,
		onMeasure
	});
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("iframe", {
		title: entry.name,
		src: previewUrl(entry.path),
		onError: () => setFailed(true),
		className: "h-full w-full border-0 bg-white"
	}, entry.path);
}
function IconPreview({ entry, onMeasure }) {
	const folder = entry.kind === "directory";
	(0, import_react.useEffect)(() => {
		onMeasure(420, 300);
	}, [onMeasure]);
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
		className: "flex max-w-full flex-col items-center gap-5 px-6 text-center",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("img", {
			src: folder ? folderIconUrl : fileIconUrl(entry),
			alt: "",
			"aria-hidden": "true",
			draggable: false,
			className: "size-24"
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: "flex min-w-0 flex-col gap-1",
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
				className: "truncate text-[15px] font-medium",
				children: entry.name
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
				className: "text-[12px] text-muted-foreground",
				children: kindLabel(entry)
			})]
		})]
	});
}
function PreviewBody({ entry, kind, onMeasure }) {
	switch (kind) {
		case "image": return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(ImagePreview, {
			entry,
			onMeasure
		});
		case "video": return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(VideoPreview, {
			entry,
			onMeasure
		});
		case "audio": return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(AudioPreview, {
			entry,
			onMeasure
		});
		case "pdf": return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(PdfPreview, {
			entry,
			onMeasure
		});
		case "text": return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(TextPreview, {
			entry,
			onMeasure
		});
		default: return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(IconPreview, {
			entry,
			onMeasure
		});
	}
}
/** The whole preview window: a draggable header, the preview, and its metadata. */
function QuickLookPanel({ entry, onClose }) {
	const kind = previewKindOf(entry);
	const headerRef = (0, import_react.useRef)(null);
	const footerRef = (0, import_react.useRef)(null);
	const measure = (0, import_react.useCallback)((width, height, fit = false) => {
		if (width <= 0 || height <= 0) return;
		const chrome = (headerRef.current?.offsetHeight ?? 44) + (footerRef.current?.offsetHeight ?? 34);
		window.api.files.setQuickLookContentSize({
			width,
			height,
			fit,
			chrome
		});
	}, []);
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
		className: "flex h-full w-full flex-col overflow-hidden rounded-xl bg-transparent text-foreground ring-1 ring-black/[0.08] backdrop-blur-2xl dark:ring-white/10",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("header", {
				ref: headerRef,
				className: "flex h-11 shrink-0 items-center gap-2.5 border-b border-border/60 bg-transparent px-4 [app-region:drag]",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("img", {
						src: entry.kind === "directory" ? folderIconUrl : fileIconUrl(entry),
						alt: "",
						"aria-hidden": "true",
						className: "size-4 shrink-0",
						draggable: false
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "min-w-0 flex-1 truncate text-[13px] font-medium",
						children: entry.name
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
						type: "button",
						title: "Close (Space)",
						onClick: onClose,
						className: "flex size-6 shrink-0 cursor-default items-center justify-center rounded-md text-muted-foreground outline-none transition-colors duration-150 ease-out-quart [app-region:no-drag] hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring/40",
						children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(X, {
							className: "size-4",
							strokeWidth: 1.5,
							"aria-hidden": "true"
						})
					})
				]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
				className: "flex min-h-0 flex-1 items-center justify-center overflow-hidden bg-transparent",
				children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(PreviewBody, {
					entry,
					kind,
					onMeasure: measure
				}, entry.path)
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("footer", {
				ref: footerRef,
				className: "flex shrink-0 items-center gap-x-4 overflow-hidden border-t border-border/60 bg-transparent px-4 py-2 text-[11px] text-muted-foreground",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "shrink-0",
						children: kindLabel(entry)
					}),
					entry.sizeBytes !== null ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "shrink-0 tabular-nums",
						children: formatSize(entry.sizeBytes)
					}) : null,
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "shrink-0",
						children: formatDate(entry.modifiedAtMs)
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						dir: "ltr",
						className: "min-w-0 flex-1 truncate text-right font-mono",
						title: entry.path,
						children: entry.path
					})
				]
			})
		]
	});
}
/**
* Root of the Quick Look window. The main process sends the entry for whichever
* row is active, so arrow keys in the file list keep the preview in step.
* Space and Escape close it; Up and Down are forwarded back to the list.
*/
function QuickLookWindow() {
	const [entry, setEntry] = (0, import_react.useState)(null);
	(0, import_react.useEffect)(() => {
		const unsubscribe = window.api.files.onQuickLookEntry((next) => setEntry(next));
		window.api.files.currentQuickLook().then((current) => {
			if (current !== null) setEntry((shown) => shown ?? current);
		}).catch(() => void 0);
		return unsubscribe;
	}, []);
	(0, import_react.useEffect)(() => {
		function onKeyDown(event) {
			if (event.metaKey || event.ctrlKey || event.altKey) return;
			if (event.key === " " || event.key === "Escape") {
				event.preventDefault();
				event.stopPropagation();
				window.api.files.closeQuickLook();
				return;
			}
			if (event.key === "ArrowDown" || event.key === "ArrowUp") {
				event.preventDefault();
				event.stopPropagation();
				window.api.files.navigateQuickLook(event.key === "ArrowDown" ? "down" : "up");
			}
		}
		window.addEventListener("keydown", onKeyDown, true);
		return () => {
			window.removeEventListener("keydown", onKeyDown, true);
		};
	}, []);
	if (entry === null) return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
		className: "flex h-full items-center justify-center rounded-xl bg-transparent text-[13px] text-muted-foreground backdrop-blur-2xl",
		children: "Loading preview…"
	});
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(QuickLookPanel, {
		entry,
		onClose: () => window.api.files.closeQuickLook()
	});
}
// src/renderer/src/preview.tsx
(0, import_client.createRoot)(document.getElementById("root")).render(/* @__PURE__ */ (0, import_jsx_runtime.jsx)(import_react.StrictMode, { children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(QuickLookWindow, {}) }));
