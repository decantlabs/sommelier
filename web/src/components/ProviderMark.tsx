import type { AgentProvider } from "../api/types";

type ProviderAsset = {
  file: string;
  mono?: boolean;
};

// Static marks from @lobehub/icons-static-svg 1.107.0. License is bundled with the assets.
const PROVIDER_ASSETS: Record<AgentProvider, ProviderAsset> = {
  Claude: { file: "claude-color.svg" },
  Codex: { file: "openai.svg", mono: true },
  Gemini: { file: "gemini-color.svg" },
  DeepSeek: { file: "deepseek-color.svg" },
  Kimi: { file: "kimi-color.svg" },
  Mistral: { file: "mistral-color.svg" },
  Muse: { file: "muse-color.svg" },
  Meta: { file: "meta-color.svg" },
  Qwen: { file: "qwen-color.svg" },
  GLM: { file: "zhipu-color.svg" },
  MiniMax: { file: "minimax-color.svg" },
  Grok: { file: "grok.svg", mono: true },
  MiMo: { file: "xiaomimimo.svg", mono: true },
  Doubao: { file: "doubao-color.svg" },
  StepFun: { file: "stepfun-color.svg" },
  Yi: { file: "yi-color.svg" },
  Cohere: { file: "cohere-color.svg" },
  Perplexity: { file: "perplexity-color.svg" },
  Nvidia: { file: "nvidia-color.svg" },
  Groq: { file: "groq.svg", mono: true },
  Ollama: { file: "ollama.svg", mono: true },
  OpenRouter: { file: "openrouter-color.svg" },
  HuggingFace: { file: "huggingface-color.svg" },
  Bedrock: { file: "bedrock-color.svg" },
  Vertex: { file: "vertexai-color.svg" },
  Copilot: { file: "githubcopilot.svg", mono: true },
  Cursor: { file: "cursor.svg", mono: true },
  Windsurf: { file: "windsurf.svg", mono: true },
  Cline: { file: "cline.svg", mono: true },
  OpenCode: { file: "opencode.svg", mono: true },
  KiloCode: { file: "kilocode.svg", mono: true },
  RooCode: { file: "roocode.svg", mono: true },
  Amp: { file: "amp-color.svg" },
  Replit: { file: "replit-color.svg" },
  v0: { file: "v0.svg", mono: true },
};

const PROVIDER_RULES: [RegExp, AgentProvider][] = [
  // Specific coding harnesses / tools first when explicitly named
  [/\b(?:github-?copilot|copilot)\b/, "Copilot"],
  [/\bcursor\b/, "Cursor"],
  [/\bwindsurf\b/, "Windsurf"],
  [/\bcline\b/, "Cline"],
  [/\bopencode\b/, "OpenCode"],
  [/\bkilo(?:-?code)?\b/, "KiloCode"],
  [/\broo(?:-?code)?\b/, "RooCode"],
  [/\bamp(?:-?code)?\b/, "Amp"],
  [/\breplit\b/, "Replit"],
  [/\bv0\b/, "v0"],
  // Model & vendor families
  [/claude|sonnet|opus|haiku|anthropic/, "Claude"],
  [/codex|openai|gpt|\bo[134](?:-|$|\b)/, "Codex"],
  [/gemini/, "Gemini"],
  [/deepseek/, "DeepSeek"],
  [/kimi|moonshot/, "Kimi"],
  [/mistral|codestral|devstral|mixtral|pixtral/, "Mistral"],
  [/muse/, "Muse"],
  [/llama|\bmeta(?:-llama)?\b/, "Meta"],
  [/qwen|qwq|tongyi|alibaba/, "Qwen"],
  [/zhipu|chatglm|\bglm(?:-|\d|\b)/, "GLM"],
  [/minimax/, "MiniMax"],
  [/grok|\bxai\b/, "Grok"],
  [/mimo|xiaomi/, "MiMo"],
  [/doubao|seed-?coder|bytedance/, "Doubao"],
  [/stepfun|\bstep-?\d/, "StepFun"],
  [/\byi(?:-|\d|\b)|01-ai|zeroone/, "Yi"],
  [/cohere|command-?[ar]/, "Cohere"],
  [/perplexity|sonar/, "Perplexity"],
  [/nvidia|nemotron/, "Nvidia"],
  [/\bgroq\b/, "Groq"],
  [/ollama/, "Ollama"],
  [/openrouter/, "OpenRouter"],
  [/huggingface|hugging-face/, "HuggingFace"],
  [/bedrock/, "Bedrock"],
  [/vertex/, "Vertex"],
];

function matchProviderText(text: string): AgentProvider | undefined {
  const lower = text.toLowerCase();
  if (!lower) return undefined;
  for (const [pattern, provider] of PROVIDER_RULES) {
    if (pattern.test(lower)) return provider;
  }
  return undefined;
}

/**
 * Infers the AI model provider using the most specific signal first:
 * 1. Explicit model string
 * 2. Agent/worker name (e.g. `opus-queue-async`, `deepseek-worker`, `kimi-k2`)
 * 3. Agent class (only falls back to `agy` -> Gemini if neither model nor name specifies another family)
 */
export function inferProvider(model?: string, cls?: string, name?: string): AgentProvider | undefined {
  const fromModel = matchProviderText(model ?? "");
  if (fromModel) return fromModel;

  const fromName = matchProviderText(name ?? "");
  if (fromName) return fromName;

  const fromClass = matchProviderText(cls ?? "");
  if (fromClass) return fromClass;

  const clsLower = (cls ?? "").toLowerCase();
  if (clsLower.includes("agy")) {
    return "Gemini";
  }
  return undefined;
}

export function ProviderMark({ provider, size = 16 }: { provider: AgentProvider; size?: number }) {
  const asset = PROVIDER_ASSETS[provider] ?? PROVIDER_ASSETS.Codex;
  return (
    <img
      className="provider-mark"
      data-provider={provider}
      data-mono={asset.mono ? "true" : undefined}
      src={`${import.meta.env.BASE_URL}assets/providers/${asset.file}`}
      width={size}
      height={size}
      alt=""
      aria-hidden="true"
    />
  );
}

export function ProviderLabel({
  provider,
  size = 16,
  suffix,
}: {
  provider: AgentProvider;
  size?: number;
  suffix?: string;
}) {
  return (
    <span className="provider-label">
      <ProviderMark provider={provider} size={size} />
      <span>
        {provider}
        {suffix ?? ""}
      </span>
    </span>
  );
}
