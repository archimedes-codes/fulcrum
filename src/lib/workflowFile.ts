import type { AutoGuards, StageDto } from "./tauri";

export const WORKFLOW_FILE_FORMAT = "fulcrum.workflow" as const;
export const WORKFLOW_FILE_VERSION = 1 as const;

export interface WorkflowPositionSpec {
  x: number;
  y: number;
}

export interface WorkflowSettingsSpec {
  strict: boolean;
  autoMaxSteps: number | null;
  autoCeilingUsd: number | null;
}

export interface WorkflowNodeSpec {
  /** Stable slug identifier (e.g. `"research"`, `"in-progress"`). */
  id: string;
  /** Display name shown on the board column and canvas node. */
  label: string;
  /** Skill launched when a session starts in this column (`null` = none). */
  skill: string | null;
  /** Whether a card auto-advances when its session marks done. */
  auto: boolean;
  /** Optional extra prompt prepended before the column's skill launch. */
  promptPrefix: string | null;
  /** Hand-arranged canvas position (`null` = dagre auto-layout). */
  position: WorkflowPositionSpec | null;
  /**
   * Whether outgoing edges are explicitly configured (`"explicit"`, including
   * terminal nodes with zero edges) or unconfigured/implicit (`"implicit"`,
   * falling back to `sortOrder + 1` per ADR 0099).
   */
  transitions: "implicit" | "explicit";
}

export interface WorkflowEdgeSpec {
  from: string;
  to: string;
  outcome: string | null;
}

/**
 * Portable, n8n-style JSON representation of a Space workflow (`.workflow.json`).
 */
export interface WorkflowDocument {
  format: typeof WORKFLOW_FILE_FORMAT;
  version: typeof WORKFLOW_FILE_VERSION;
  name: string;
  description?: string;
  exportedAt?: string;
  settings: WorkflowSettingsSpec;
  nodes: WorkflowNodeSpec[];
  edges: WorkflowEdgeSpec[];
}

export interface SavedWorkflowPreset {
  id: string;
  name: string;
  savedAt: number;
  document: WorkflowDocument;
}

export type ParseWorkflowResult =
  | { ok: true; document: WorkflowDocument }
  | { ok: false; error: string };

const SLUG_RE = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;

function normalizeSlug(raw: string): string {
  return raw
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
}

/**
 * Build a portable `WorkflowDocument` from a Space's live board stages and
 * workflow-level settings.
 */
export function buildWorkflowDocument(params: {
  name: string;
  description?: string;
  stages: readonly StageDto[];
  strict: boolean;
  guards: AutoGuards;
  exportedAt?: string;
}): WorkflowDocument {
  const ordered = [...params.stages].sort((a, b) => a.sortOrder - b.sortOrder);
  const nodes: WorkflowNodeSpec[] = [];
  const edges: WorkflowEdgeSpec[] = [];

  for (const stage of ordered) {
    const hasPos =
      typeof stage.positionX === "number" &&
      Number.isFinite(stage.positionX) &&
      typeof stage.positionY === "number" &&
      Number.isFinite(stage.positionY);

    nodes.push({
      id: stage.slug,
      label: stage.label,
      skill: stage.onEnterSkill ?? null,
      auto: Boolean(stage.auto),
      promptPrefix: stage.promptPrefix ?? null,
      position: hasPos
        ? { x: Math.round(stage.positionX!), y: Math.round(stage.positionY!) }
        : null,
      transitions: stage.nextSlugs === null ? "implicit" : "explicit",
    });

    if (Array.isArray(stage.nextSlugs)) {
      for (let i = 0; i < stage.nextSlugs.length; i++) {
        const to = stage.nextSlugs[i];
        if (!to) continue;
        const rawOutcome = stage.nextOutcomes?.[i] ?? null;
        const outcome =
          typeof rawOutcome === "string" && rawOutcome.trim() !== ""
            ? rawOutcome.trim()
            : null;
        edges.push({ from: stage.slug, to, outcome });
      }
    }
  }

  const trimmedName = params.name.trim() || "Untitled Workflow";
  const trimmedDesc = params.description?.trim();

  return {
    format: WORKFLOW_FILE_FORMAT,
    version: WORKFLOW_FILE_VERSION,
    name: trimmedName,
    ...(trimmedDesc ? { description: trimmedDesc } : {}),
    ...(params.exportedAt ? { exportedAt: params.exportedAt } : {}),
    settings: {
      strict: Boolean(params.strict),
      autoMaxSteps: params.guards.maxSteps ?? null,
      autoCeilingUsd: params.guards.ceilingUsd ?? null,
    },
    nodes,
    edges,
  };
}

/** Pretty-print a workflow document as 2-space JSON with trailing newline. */
export function serializeWorkflowDocument(doc: WorkflowDocument): string {
  return JSON.stringify(doc, null, 2) + "\n";
}

/** Build a clean filename (`feature-delivery.workflow.json`) for export. */
export function workflowFilename(name: string): string {
  const slug = normalizeSlug(name) || "workflow";
  return `${slug}.workflow.json`;
}

/**
 * Parse and strictly validate a `.workflow.json` string.
 */
export function parseWorkflowDocument(raw: string): ParseWorkflowResult {
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    return { ok: false, error: `Invalid JSON: ${msg}` };
  }

  if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
    return { ok: false, error: "Workflow file must be a JSON object." };
  }
  const obj = parsed as Record<string, unknown>;

  if (obj.format !== undefined && obj.format !== WORKFLOW_FILE_FORMAT) {
    return {
      ok: false,
      error: `Unsupported workflow format "${String(obj.format)}" (expected "${WORKFLOW_FILE_FORMAT}").`,
    };
  }
  if (obj.version !== undefined && obj.version !== WORKFLOW_FILE_VERSION) {
    return {
      ok: false,
      error: `Unsupported workflow version ${String(obj.version)} (expected ${WORKFLOW_FILE_VERSION}).`,
    };
  }

  if (!Array.isArray(obj.nodes) || obj.nodes.length === 0) {
    return { ok: false, error: "Workflow must contain at least one node in `nodes`." };
  }

  const seenIds = new Set<string>();
  const rawNodes: Array<{
    spec: Omit<WorkflowNodeSpec, "transitions">;
    explicitTransitions: "implicit" | "explicit" | undefined;
  }> = [];

  for (let i = 0; i < obj.nodes.length; i++) {
    const entry = obj.nodes[i];
    if (typeof entry !== "object" || entry === null || Array.isArray(entry)) {
      return { ok: false, error: `Node at index ${i} must be an object.` };
    }
    const n = entry as Record<string, unknown>;
    const rawLabel = typeof n.label === "string" ? n.label.trim() : "";
    const rawId = typeof n.id === "string" ? n.id.trim() : "";
    const id = rawId !== "" ? normalizeSlug(rawId) : normalizeSlug(rawLabel);
    if (!id || !SLUG_RE.test(id)) {
      return {
        ok: false,
        error: `Node at index ${i} is missing a valid id or label.`,
      };
    }
    if (seenIds.has(id)) {
      return { ok: false, error: `Duplicate node id "${id}".` };
    }
    seenIds.add(id);

    const label = rawLabel || id;
    let skill: string | null = null;
    if (n.skill !== undefined && n.skill !== null) {
      if (typeof n.skill !== "string") {
        return { ok: false, error: `Node "${id}" has a non-string \`skill\`.` };
      }
      skill = n.skill.trim() || null;
    }

    const auto = Boolean(n.auto);

    let promptPrefix: string | null = null;
    if (n.promptPrefix !== undefined && n.promptPrefix !== null) {
      if (typeof n.promptPrefix !== "string") {
        return { ok: false, error: `Node "${id}" has a non-string \`promptPrefix\`.` };
      }
      promptPrefix = n.promptPrefix;
    }

    let position: WorkflowPositionSpec | null = null;
    if (n.position !== undefined && n.position !== null) {
      if (typeof n.position !== "object" || Array.isArray(n.position)) {
        return { ok: false, error: `Node "${id}" has an invalid \`position\`.` };
      }
      const p = n.position as Record<string, unknown>;
      if (
        typeof p.x !== "number" ||
        !Number.isFinite(p.x) ||
        typeof p.y !== "number" ||
        !Number.isFinite(p.y)
      ) {
        return {
          ok: false,
          error: `Node "${id}" \`position\` must have finite numeric x and y.`,
        };
      }
      position = { x: p.x, y: p.y };
    }

    let explicitTransitions: "implicit" | "explicit" | undefined;
    if (n.transitions !== undefined) {
      if (n.transitions !== "implicit" && n.transitions !== "explicit") {
        return {
          ok: false,
          error: `Node "${id}" \`transitions\` must be "implicit" or "explicit".`,
        };
      }
      explicitTransitions = n.transitions;
    }

    rawNodes.push({
      spec: { id, label, skill, auto, promptPrefix, position },
      explicitTransitions,
    });
  }

  const edges: WorkflowEdgeSpec[] = [];
  if (obj.edges !== undefined) {
    if (!Array.isArray(obj.edges)) {
      return { ok: false, error: "`edges` must be an array." };
    }
    const seenPairs = new Set<string>();
    for (let i = 0; i < obj.edges.length; i++) {
      const entry = obj.edges[i];
      if (typeof entry !== "object" || entry === null || Array.isArray(entry)) {
        return { ok: false, error: `Edge at index ${i} must be an object.` };
      }
      const e = entry as Record<string, unknown>;
      const from = typeof e.from === "string" ? normalizeSlug(e.from) : "";
      const to = typeof e.to === "string" ? normalizeSlug(e.to) : "";
      if (!from || !seenIds.has(from)) {
        return {
          ok: false,
          error: `Edge ${i} references unknown source node "${String(e.from ?? "")}".`,
        };
      }
      if (!to || !seenIds.has(to)) {
        return {
          ok: false,
          error: `Edge ${i} references unknown target node "${String(e.to ?? "")}".`,
        };
      }
      if (from === to) {
        return {
          ok: false,
          error: `Edge ${i} on "${from}" cannot loop back to itself.`,
        };
      }
      const pairKey = `${from}->${to}`;
      if (seenPairs.has(pairKey)) continue;
      seenPairs.add(pairKey);

      let outcome: string | null = null;
      if (e.outcome !== undefined && e.outcome !== null) {
        if (typeof e.outcome !== "string") {
          return { ok: false, error: `Edge ${i} has a non-string \`outcome\`.` };
        }
        outcome = e.outcome.trim() || null;
      }
      edges.push({ from, to, outcome });
    }
  }

  const outgoingSet = new Set(edges.map((e) => e.from));
  const nodes: WorkflowNodeSpec[] = rawNodes.map(({ spec, explicitTransitions }) => ({
    ...spec,
    transitions:
      explicitTransitions ?? (outgoingSet.has(spec.id) ? "explicit" : "implicit"),
  }));

  const rawSettings =
    typeof obj.settings === "object" && obj.settings !== null && !Array.isArray(obj.settings)
      ? (obj.settings as Record<string, unknown>)
      : {};

  let autoMaxSteps: number | null = null;
  if (rawSettings.autoMaxSteps !== undefined && rawSettings.autoMaxSteps !== null) {
    if (
      typeof rawSettings.autoMaxSteps !== "number" ||
      !Number.isInteger(rawSettings.autoMaxSteps) ||
      rawSettings.autoMaxSteps < 0
    ) {
      return {
        ok: false,
        error: "`settings.autoMaxSteps` must be a non-negative integer or null.",
      };
    }
    autoMaxSteps = rawSettings.autoMaxSteps;
  }

  let autoCeilingUsd: number | null = null;
  if (rawSettings.autoCeilingUsd !== undefined && rawSettings.autoCeilingUsd !== null) {
    if (
      typeof rawSettings.autoCeilingUsd !== "number" ||
      !Number.isFinite(rawSettings.autoCeilingUsd) ||
      rawSettings.autoCeilingUsd < 0
    ) {
      return {
        ok: false,
        error: "`settings.autoCeilingUsd` must be a non-negative number or null.",
      };
    }
    autoCeilingUsd = rawSettings.autoCeilingUsd;
  }

  const name =
    typeof obj.name === "string" && obj.name.trim() !== ""
      ? obj.name.trim()
      : "Imported Workflow";
  const description =
    typeof obj.description === "string" && obj.description.trim() !== ""
      ? obj.description.trim()
      : undefined;
  const exportedAt =
    typeof obj.exportedAt === "string" && obj.exportedAt.trim() !== ""
      ? obj.exportedAt.trim()
      : undefined;

  return {
    ok: true,
    document: {
      format: WORKFLOW_FILE_FORMAT,
      version: WORKFLOW_FILE_VERSION,
      name,
      ...(description ? { description } : {}),
      ...(exportedAt ? { exportedAt } : {}),
      settings: {
        strict: Boolean(rawSettings.strict),
        autoMaxSteps,
        autoCeilingUsd,
      },
      nodes,
      edges,
    },
  };
}

/**
 * Trigger a `.workflow.json` download in the browser / Tauri webview.
 */
export function downloadWorkflowFile(doc: WorkflowDocument): void {
  const json = serializeWorkflowDocument(doc);
  const blob = new Blob([json], { type: "application/json" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = workflowFilename(doc.name);
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}
