import {
  WORKFLOW_FILE_FORMAT,
  WORKFLOW_FILE_VERSION,
  type WorkflowDocument,
} from "./workflowFile";

export const DEFAULT_SKILLS_REPO_URL =
  "https://github.com/archimedes-codes/skills";

export type OnboardingStepId =
  | "providers"
  | "theme"
  | "workflows"
  | "skills"
  | "space";

export interface OnboardingStepMeta {
  id: OnboardingStepId;
  shortLabel: string;
  title: string;
}

export const ONBOARDING_STEPS: readonly OnboardingStepMeta[] = [
  { id: "providers", shortLabel: "Models", title: "Connect a model provider" },
  { id: "theme", shortLabel: "Theme", title: "Choose your theme" },
  {
    id: "workflows",
    shortLabel: "Workflows",
    title: "How Tasks & Workflows work",
  },
  {
    id: "skills",
    shortLabel: "Skills & Agents",
    title: "Install default skills & agents",
  },
  { id: "space", shortLabel: "First Space", title: "Open your first Space" },
] as const;

/**
 * The default board workflow (matching the `default` workflow configured in the
 * Fulcrum space):
 * Backlog → Research (auto, $research, worktree prefix) → Specify (auto, $specify)
 * → Implement (auto, $implement) → Done (auto) → Archive.
 */
export const DEFAULT_WORKFLOW_DOCUMENT: WorkflowDocument = {
  format: WORKFLOW_FILE_FORMAT,
  version: WORKFLOW_FILE_VERSION,
  name: "Default",
  description:
    "Structured development pipeline: research in a worktree, specify a plan, implement, and ship — auto-advancing between stages.",
  settings: {
    strict: false,
    autoMaxSteps: null,
    autoCeilingUsd: null,
  },
  nodes: [
    {
      id: "backlog",
      label: "Backlog",
      skill: null,
      auto: false,
      promptPrefix: null,
      position: null,
      transitions: "explicit",
    },
    {
      id: "research",
      label: "Research",
      skill: "research",
      auto: true,
      promptPrefix: "create a worktree $trees-and-branches",
      position: null,
      transitions: "explicit",
    },
    {
      id: "approved",
      label: "Specify",
      skill: "specify",
      auto: true,
      promptPrefix: null,
      position: null,
      transitions: "explicit",
    },
    {
      id: "doing",
      label: "Implement",
      skill: "implement",
      auto: true,
      promptPrefix: null,
      position: null,
      transitions: "explicit",
    },
    {
      id: "done",
      label: "Done",
      skill: null,
      auto: true,
      promptPrefix: null,
      position: null,
      transitions: "explicit",
    },
    {
      id: "archive",
      label: "Archive",
      skill: null,
      auto: false,
      promptPrefix: null,
      position: null,
      transitions: "implicit",
    },
  ],
  edges: [
    { from: "backlog", to: "research", outcome: null },
    { from: "research", to: "approved", outcome: null },
    { from: "approved", to: "doing", outcome: null },
    { from: "doing", to: "done", outcome: null },
    { from: "done", to: "archive", outcome: null },
  ],
};

/**
 * Format an inline built-in skill block matching `expandSkillMentions`'s exact
 * `<skill>` grammar so `MessageBubble` collapses it into a native `Skill` card
 * while the model receives the complete instructions.
 */
function formatBuiltinSkillMessage(
  userLine: string,
  skillName: string,
  skillBody: string,
): string {
  return (
    `${userLine}\n\n` +
    `<skill name="${skillName}" location="archimedes://built-in/${skillName}/SKILL.md">\n` +
    `References are relative to archimedes://built-in/${skillName}.\n\n` +
    `${skillBody.trim()}\n` +
    `</skill>`
  );
}

const SKILLS_WALKTHROUGH_SKILL_BODY = `# Fulcrum Starter Skills & Agents Setup

You are guiding a user through onboarding into **Fulcrum**.

## Goal
Fetch the official default kit of skills and subagents from **${DEFAULT_SKILLS_REPO_URL}**, install them into the user's \`~/.agents\` directory (where Fulcrum discovers user-level \`skills/\` and \`agents/\`), and walk the user through what each one does.

## Steps
1. **Check what is already installed** in the current directory (\`~/.agents\`, specifically \`~/.agents/skills/\` and \`~/.agents/agents/\`) so you know whether this is a fresh install or an update.
2. **Fetch \`${DEFAULT_SKILLS_REPO_URL}\`**:
   - Clone or download the repository into a temporary directory (for example \`git clone --depth 1 ${DEFAULT_SKILLS_REPO_URL} /tmp/archimedes-skills-kit\`, or fetch via GitHub if \`git\` is unavailable), inspect its README and directory layout (\`skills/\` and \`agents/\`), and see the exact install layout it prescribes.
   - If files with the same names already exist in \`~/.agents/\`, briefly tell the user what exists and ask (using \`ask\`) whether to overwrite/update them, keep existing ones, or install only missing ones.
   - If \`~/.agents/skills/\` and \`~/.agents/agents/\` are empty, install the kit cleanly (following the repo's own install script or copying its \`skills/\` and \`agents/\` folders into \`~/.agents/\`), then clean up any temporary clone directory.
3. **Walk the user through the kit**:
   - Present a crisp, scannable overview of the **Skills** (invoked with \`$skill-name\`) and **Agents** (invoked with \`@agent-name\` or dispatched as subagents).
   - Highlight how the core workflow skills (\`$research\`, \`$specify\`, \`$implement\`, \`$trees-and-branches\`, \`$review\`, \`$finish\`, etc.) connect to Fulcrum' **Default workflow** (\`Backlog → Research → Specify → Implement → Done → Archive\`).
   - Mention that they can inspect or tweak agent models anytime in **Settings → Agents** and browse skills via the \`$\` picker in any chat.
4. Keep your tone welcoming, concise, and practical. Let the user know they can ask follow-up questions here or click **Continue** below to open their first Space.`;

/**
 * Built-in prompt + `<skill>` block dispatched in onboarding Step 4.
 */
export function buildSkillsWalkthroughPrompt(): string {
  return formatBuiltinSkillMessage(
    "Let's fetch the default skills and agents from github.com/archimedes-codes/skills and walk through what they do. $archimedes-skills-setup",
    "archimedes-skills-setup",
    SKILLS_WALKTHROUGH_SKILL_BODY,
  );
}

const SPACE_INTRO_SKILL_BODY = `# Space Introduction & Fulcrum Readiness

This is the user's **first-time introduction** to this Space in **Fulcrum**.

## Goal
Read and understand the project in the current working directory, give the user a clear orientation, and help get the Space ready to work smoothly with Fulcrum.

## Steps
1. **Survey the Space** (read-only first — do not edit files without asking):
   - Inspect the top-level directory structure, \`README*\`, git branch/status, and key manifests (\`package.json\`, \`Cargo.toml\`, \`pyproject.toml\`, \`go.mod\`, \`Makefile\`, etc.).
   - Check for existing agent instructions (\`AGENTS.md\`, \`CLAUDE.md\`, \`.cursorrules\`) and any project-local \`.agents/skills/\` or \`.agents/agents/\`.
   - Check what build, lint, and test commands the project uses.
2. **Present a concise briefing**:
   - **What this Space is**: 2–3 sentences summarizing the project, tech stack, and layout.
   - **Build & test commands**: the exact commands you discovered (or note if none were obvious).
   - **Fulcrum readiness check**:
     - Whether an \`AGENTS.md\` (agent guide with build/test/conventions) already exists or would be valuable to create.
     - Whether project-local skills/agents or workflow tweaks (e.g. matching the Task board's stages) would help.
3. **Offer concrete next steps** (ask before editing files):
   - Offer 2–3 helpful starting actions — for example: drafting/improving \`AGENTS.md\` so every future session knows the build bar, creating a first Task card on the board, or diving straight into a feature or bug the user has in mind.

Keep the response crisp, well-structured, and ready to act on.`;

/**
 * Built-in prompt + `<skill>` block dispatched ONCE per Space when opened from
 * onboarding Step 5.
 */
export function buildSpaceIntroPrompt(spaceName: string): string {
  const cleanName = spaceName.trim() || "this Space";
  return formatBuiltinSkillMessage(
    `Welcome to ${cleanName} — inspect this project and help get it ready for Fulcrum. $space-onboarding`,
    "space-onboarding",
    SPACE_INTRO_SKILL_BODY,
  );
}
