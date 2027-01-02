import { t } from "../../../i18n/translate";
/**
 * Dim tool display strategy — workspace tools (exec/read/write/edit/glob/grep),
 * interactive questions (ask_user), code mode (run_js), subagents (agent),
 * branches, goals, recall, skills, web, todos, and resource grants.
 *
 * Pure logic — no React. Consumed by ./index's TOOL_STRATEGY_BUILDERS.
 */
import type { ToolPart } from "@codesesh/contract";
import type {
  DiffBlock,
  DiffLineItem,
  QuestionListItem,
  TaskListItem,
  ToolOutputContent,
} from "../../tool-output/types";
import {
  BookOpenText,
  Bot,
  CircleHelp,
  Clock3,
  Folder,
  GitBranch,
  Globe,
  Image,
  ListTodo,
  PanelsTopLeft,
  Plug,
  Search,
  SquareTerminal,
  Target,
  Wrench,
} from "../../ui/icons";
import type { ToolDetailItem } from "../codex-tool";
import { buildStructuredDiffFromTexts, getDiffBlockLabel, splitDiffChunkLines } from "../diff";
import {
  getDisplayPath,
  getDisplayTextWithRelativePaths,
  getFilePathFromInput,
} from "../path-extract";
import {
  buildSemanticOutputContent,
  compactText,
  getOutputOrErrorText,
  toPlainText,
  toRecord,
  toStringValue,
  type NormalizedToolState,
  type ToolDisplayStrategy,
  type ToolStrategyOptions,
} from "../tool-normalize";
import { buildCodeExecutionStrategy } from "./code-execution";
import {
  EMPTY_TOOL_OUTPUT,
  buildDefaultToolStrategy,
  buildFileEditStrategy,
  buildFileReadStrategy,
  buildFileWriteStrategy,
  buildSearchToolStrategy,
  buildShellToolStrategy,
} from "./shared";

function formatWallTime(ms: number): string {
  if (!Number.isFinite(ms) || ms < 0) return "";
  if (ms < 1000) return `${Math.round(ms)} ms`;
  return `${(ms / 1000).toFixed(ms < 10_000 ? 1 : 0)} s`;
}

function parseUnifiedHunks(hunks: string, label: string): DiffBlock[] {
  if (!hunks.trim()) return [];
  const rawLines = splitDiffChunkLines(hunks);
  const lines: DiffLineItem[] = rawLines.map((line) => {
    if (line.startsWith("+") && !line.startsWith("+++ ")) {
      return { type: "add", text: line.slice(1) };
    }
    if (line.startsWith("-") && !line.startsWith("--- ")) {
      return { type: "remove", text: line.slice(1) };
    }
    if (line.startsWith(" ")) {
      return { type: "context", text: line.slice(1) };
    }
    return { type: "context", text: line };
  });
  return lines.length > 0 ? [{ label, lines }] : [];
}

function buildDimEditDiffBlocks(state: NormalizedToolState, filePath: string): DiffBlock[] {
  const metadata = toRecord(state.metadataValue);
  const fileChange = toRecord(metadata.fileChange);
  const label = getDiffBlockLabel(filePath);

  const hunks =
    toStringValue(metadata.hunks) ||
    toStringValue(fileChange.hunks) ||
    toStringValue(metadata.diff);
  if (hunks.trim()) {
    const parsed = parseUnifiedHunks(hunks, label);
    if (parsed.length > 0) return parsed;
  }

  const input = toRecord(state.inputValue);
  if (Array.isArray(input.edits)) {
    const blocks = input.edits.flatMap((entry) => {
      const edit = toRecord(entry);
      return buildStructuredDiffFromTexts(
        filePath,
        toStringValue(edit.oldText) || toStringValue(edit.old_string),
        toStringValue(edit.newText) || toStringValue(edit.new_string),
      );
    });
    if (blocks.length > 0) return blocks;
  }

  return buildStructuredDiffFromTexts(
    filePath,
    toStringValue(input.oldText) || toStringValue(input.old_string),
    toStringValue(input.newText) || toStringValue(input.new_string),
  );
}

function readAskUserAnswerMap(metadata: Record<string, unknown>): Map<string, string[]> {
  const answers = new Map<string, string[]>();
  const raw = metadata.answers;
  if (Array.isArray(raw)) {
    for (const entry of raw) {
      const item = toRecord(entry);
      const id = toPlainText(item.questionId) || toPlainText(item.question_id);
      if (!id) continue;
      const selected = Array.isArray(item.selected)
        ? item.selected.map(toPlainText).filter(Boolean)
        : [];
      const custom = toPlainText(item.custom);
      const combined = custom ? [...selected, custom] : selected;
      if (combined.length > 0) answers.set(id, combined);
    }
    return answers;
  }
  if (raw && typeof raw === "object" && !Array.isArray(raw)) {
    for (const [key, value] of Object.entries(raw as Record<string, unknown>)) {
      if (Array.isArray(value)) {
        const values = value.map(toPlainText).filter(Boolean);
        if (values.length > 0) answers.set(key, values);
      } else {
        const text = toPlainText(value);
        if (text) answers.set(key, [text]);
      }
    }
  }
  return answers;
}

function buildAskUserQuestions(
  input: Record<string, unknown>,
  metadata: Record<string, unknown>,
): QuestionListItem[] {
  const rawQuestions = Array.isArray(input.questions)
    ? input.questions
    : Array.isArray(input.items)
      ? input.items
      : [];
  const answers = readAskUserAnswerMap(metadata);
  const declined = metadata.declined === true;
  const timedOut = metadata.code === "ask_user_timed_out";

  return rawQuestions.flatMap((entry, index) => {
    const item = toRecord(entry);
    const question = toStringValue(item.question);
    if (!question) return [];
    const header = toStringValue(item.header) || undefined;
    const id =
      toPlainText(item.id) ||
      toPlainText(item.questionId) ||
      toPlainText(item.question_id) ||
      String(index + 1);
    const options = (Array.isArray(item.options) ? item.options : []).flatMap((opt) => {
      const option = toRecord(opt);
      const rawLabel = toStringValue(option.label);
      if (!rawLabel) return [];
      const label = rawLabel.replace(/\s*\(Recommended\)\s*$/i, "");
      return [
        {
          label,
          description: toStringValue(option.description) || undefined,
          recommended: label !== rawLabel || option.recommended === true || undefined,
        },
      ];
    });
    const matchedAnswers = answers.get(id) ?? (header ? answers.get(header) : undefined) ?? [];
    return [
      {
        header,
        question,
        options,
        answers: matchedAnswers,
        unansweredLabel:
          matchedAnswers.length === 0
            ? timedOut
              ? t("Timed out")
              : declined
                ? "Declined"
                : undefined
            : undefined,
      },
    ];
  });
}

function summarizeTodos(items: unknown[]): { tasks: TaskListItem[]; summary: string } {
  const counts = new Map<string, number>();
  const tasks: TaskListItem[] = items.map((entry) => {
    const item = toRecord(entry);
    const rawStatus = toStringValue(item.status).toLowerCase();
    const status: TaskListItem["status"] =
      rawStatus === "completed" || rawStatus === "done"
        ? "completed"
        : rawStatus === "in_progress"
          ? "in_progress"
          : rawStatus === "error" || rawStatus === "failed"
            ? "error"
            : "pending";
    counts.set(status, (counts.get(status) ?? 0) + 1);
    return {
      label: toStringValue(item.content) || toStringValue(item.title) || t("Untitled task"),
      status,
      detail:
        rawStatus === "cancelled"
          ? rawStatus
          : toStringValue(item.priority) || toStringValue(item.activeForm) || undefined,
    };
  });
  return {
    tasks,
    summary: [...counts.entries()].map(([status, count]) => `${count} ${status}`).join(" · "),
  };
}

export function buildDimToolStrategy(
  tool: ToolPart,
  state: NormalizedToolState,
  baseDirectory?: string,
  options?: ToolStrategyOptions,
): ToolDisplayStrategy {
  const includeOutput = options?.includeOutput ?? true;
  const defaultStrategy = buildDefaultToolStrategy(tool, state, baseDirectory, options);
  const key = tool.tool.trim().toLowerCase();
  const input = toRecord(state.inputValue);
  const metadata = toRecord(state.metadataValue);
  const filePath = getFilePathFromInput(state.inputValue) || toStringValue(metadata.path);
  const displayPath = getDisplayPath(filePath, baseDirectory);

  if (key === "exec" || key === "exec_command" || key === "run_command" || key === "bash") {
    const isBackground = input.runInBackground === true;
    const command = toStringValue(input.command) || toStringValue(metadata.command);
    const description = toPlainText(input.title) || toPlainText(input.description);
    const shell = buildShellToolStrategy({
      defaultStrategy,
      state,
      title: isBackground ? "exec · background" : "exec",
      command,
      description,
      baseDirectory,
      includeOutput,
    });
    const details: ToolDetailItem[] = [...shell.details];
    const cwd = toStringValue(input.cwd) || toStringValue(metadata.cwd);
    if (cwd && cwd !== baseDirectory) {
      details.push({ label: t("Workdir"), value: getDisplayPath(cwd, baseDirectory) });
    }
    if (typeof metadata.exitCode === "number") {
      details.push({ label: t("Exit code"), value: String(metadata.exitCode) });
    }
    const signal = toPlainText(metadata.signal);
    if (signal) {
      details.push({ label: t("Signal"), value: signal });
    }
    if (typeof metadata.wallTimeMs === "number") {
      const formatted = formatWallTime(metadata.wallTimeMs);
      if (formatted) details.push({ label: t("Wall time"), value: formatted });
    }
    if (isBackground) {
      const bg = toRecord(metadata.backgroundTask);
      const taskId = toPlainText(bg.taskId) || toPlainText(metadata.taskId);
      if (taskId) details.push({ label: "Task ID", value: taskId });
    }
    return { ...shell, details };
  }

  if (key === "exec_stop") {
    const taskId = toPlainText(input.taskId) || toPlainText(metadata.task_id);
    const status = toPlainText(metadata.status);
    return {
      ...defaultStrategy,
      Icon: SquareTerminal,
      title: "exec_stop",
      secondaryText: [taskId, status].filter(Boolean).join(" · ") || undefined,
      details: [
        ...(taskId ? [{ label: "Task ID", value: taskId }] : []),
        ...(status ? [{ label: t("Status"), value: status }] : []),
      ],
      showInputPreview: false,
    };
  }

  if (key === "read" || key === "read_file" || key === "cat") {
    const details: ToolDetailItem[] = [];
    const offset =
      typeof input.offset === "number"
        ? input.offset
        : typeof metadata.offset === "number"
          ? metadata.offset
          : undefined;
    const limit =
      typeof input.limit === "number"
        ? input.limit
        : typeof metadata.limit === "number"
          ? metadata.limit
          : undefined;
    if (offset !== undefined) {
      details.push({ label: t("Offset"), value: String(offset) });
    }
    if (limit !== undefined) {
      details.push({ label: t("Lines"), value: String(limit) });
    }
    if (typeof metadata.totalLines === "number") {
      details.push({ label: t("Total"), value: String(metadata.totalLines) });
    }
    return buildFileReadStrategy({
      defaultStrategy,
      state,
      filePath,
      displayPath,
      details,
      includeOutput,
      outputContent: () => {
        const semantic = buildSemanticOutputContent(state.outputValue);
        if (semantic?.kind === "media") return semantic;
        return null;
      },
    });
  }

  if (key === "write" || key === "write_file") {
    const fileChange = toRecord(metadata.fileChange);
    const hunks = toStringValue(metadata.hunks) || toStringValue(fileChange.hunks);
    if (
      includeOutput &&
      state.status !== "error" &&
      hunks.trim() &&
      (metadata.operation === "modify" || fileChange.operation === "modify")
    ) {
      const blocks = parseUnifiedHunks(hunks, getDiffBlockLabel(displayPath || filePath));
      if (blocks.length > 0) {
        return {
          ...buildFileWriteStrategy({
            defaultStrategy,
            state,
            filePath,
            displayPath,
            includeOutput,
          }),
          outputContent: { kind: "structured-diff", blocks },
        };
      }
    }
    return buildFileWriteStrategy({
      defaultStrategy,
      state,
      filePath,
      displayPath,
      includeOutput,
    });
  }

  if (key === "edit" || key === "edit_file") {
    return buildFileEditStrategy({
      defaultStrategy,
      displayPath,
      includeOutput,
      outputContent: () => {
        if (state.status === "error") {
          return {
            kind: "plain",
            text: getOutputOrErrorText(state),
            language: "text",
            isCode: false,
          };
        }
        const blocks = buildDimEditDiffBlocks(state, displayPath || filePath);
        return blocks.length > 0
          ? { kind: "structured-diff", blocks }
          : { kind: "plain", text: getOutputOrErrorText(state), language: "text", isCode: false };
      },
    });
  }

  if (key === "grep" || key === "rg" || key === "glob" || key === "list_files") {
    const search = buildSearchToolStrategy({
      defaultStrategy,
      state,
      title: key,
      path: toStringValue(input.path),
      pattern: toStringValue(input.pattern) || toStringValue(input.query),
      baseDirectory,
      includeOutput,
    });
    const details: ToolDetailItem[] = [...search.details];
    const includeGlob = toPlainText(input.include) || toPlainText(input.glob);
    if (includeGlob) {
      details.push({ label: "Include", value: includeGlob });
    }
    if (typeof metadata.totalMatches === "number") {
      details.push({ label: t("Matches"), value: String(metadata.totalMatches) });
    }
    const fileCount =
      typeof metadata.totalFiles === "number"
        ? metadata.totalFiles
        : typeof metadata.numFiles === "number"
          ? metadata.numFiles
          : undefined;
    if (fileCount !== undefined) {
      details.push({ label: t("Files"), value: String(fileCount) });
    }
    return { ...search, details };
  }

  if (key === "ask_user" || key === "ask_user_question" || key === "askuserquestion") {
    const questions = buildAskUserQuestions(input, metadata);
    if (questions.length > 0) {
      const answeredCount = questions.filter((q) => q.answers.length > 0).length;
      const summary =
        metadata.code === "ask_user_timed_out"
          ? t("Timed out")
          : metadata.declined === true
            ? "Declined"
            : answeredCount > 0
              ? questions
                  .filter((q) => q.answers.length > 0)
                  .slice(0, 2)
                  .map((q) => q.answers.join(", "))
                  .join(" · ")
              : `${questions.length} ${questions.length === 1 ? "question" : "questions"}`;
      return {
        ...defaultStrategy,
        Icon: CircleHelp,
        title: "ask_user",
        secondaryText: summary || undefined,
        showInputPreview: false,
        outputContent: includeOutput ? { kind: "question-list", questions } : EMPTY_TOOL_OUTPUT,
      };
    }
    return { ...defaultStrategy, Icon: CircleHelp, title: "ask_user" };
  }

  if (key === "run_js") {
    const strategy = buildCodeExecutionStrategy(tool, state, "javascript", options);
    const label = toPlainText(input.title) || compactText(input.description);
    return {
      ...strategy,
      title: "run_js",
      secondaryText: label || strategy.secondaryText,
    };
  }

  if (key === "agent") {
    const action = toPlainText(input.action).toLowerCase();
    const profile = toRecord(input.profile);
    const agentName = toPlainText(profile.name) || toPlainText(input.agentId);
    const taskTitle = toPlainText(input.title) || compactText(input.prompt);
    const model =
      toPlainText(input.modelId) ||
      toPlainText(toRecord(profile.model).modelId) ||
      toPlainText(metadata.modelId);
    const sessionId = toPlainText(metadata.sessionId) || toPlainText(metadata.memberSessionId);
    const status = toPlainText(metadata.status);
    const details: ToolDetailItem[] = [];
    if (agentName) details.push({ label: t("Agent"), value: agentName });
    if (model) details.push({ label: t("Model"), value: model });
    if (status) details.push({ label: t("Status"), value: status });
    if (sessionId) details.push({ label: "Session ID", value: sessionId });
    return {
      ...defaultStrategy,
      Icon: Bot,
      title: action ? `agent · ${action}` : "agent",
      secondaryText: [agentName, taskTitle].filter(Boolean).join(" · ") || undefined,
      details,
      showInputPreview: false,
    };
  }

  if (key === "member_approval_allow" || key === "member_approval_reject") {
    return {
      ...defaultStrategy,
      Icon: Bot,
      title: key,
      secondaryText: toPlainText(input.reason) || toPlainText(input.approvalId) || undefined,
      showInputPreview: false,
    };
  }

  if (key === "skill") {
    const name = toPlainText(input.skill_name) || toPlainText(input.name);
    return {
      ...defaultStrategy,
      Icon: Wrench,
      title: "skill",
      secondaryText: name ? getDisplayTextWithRelativePaths(name, baseDirectory) : undefined,
      showInputPreview: false,
    };
  }

  if (key === "todo_write" || key === "todowrite") {
    const rawTodos = Array.isArray(input.todos)
      ? input.todos
      : Array.isArray(input.items)
        ? input.items
        : Array.isArray(metadata.todos)
          ? metadata.todos
          : null;
    if (rawTodos) {
      const { tasks, summary } = summarizeTodos(rawTodos);
      return {
        ...defaultStrategy,
        Icon: ListTodo,
        title: key,
        secondaryText: summary || undefined,
        showInputPreview: false,
        outputContent: includeOutput ? { kind: "task-list", items: tasks } : EMPTY_TOOL_OUTPUT,
      };
    }
  }

  if (key === "web_search" || key === "websearch") {
    return {
      ...defaultStrategy,
      Icon: Search,
      title: "web_search",
      secondaryText:
        toPlainText(input.query) ||
        toPlainText(input.search_query) ||
        defaultStrategy.secondaryText,
      showInputPreview: false,
    };
  }

  if (key === "web_fetch" || key === "webfetch") {
    return {
      ...defaultStrategy,
      Icon: Globe,
      title: "web_fetch",
      secondaryText: toPlainText(input.url) || defaultStrategy.secondaryText,
      showInputPreview: false,
    };
  }

  if (key === "branch") {
    const action = toPlainText(input.action);
    const target =
      toPlainText(input.title) || toPlainText(input.branch) || compactText(input.prompt);
    return {
      ...defaultStrategy,
      Icon: GitBranch,
      title: action ? `branch · ${action}` : "branch",
      secondaryText: target || undefined,
      showInputPreview: false,
    };
  }

  if (key === "goal_update") {
    const target = toPlainText(input.title) || toPlainText(input.status) || compactText(input.goal);
    return {
      ...defaultStrategy,
      Icon: Target,
      title: "goal_update",
      secondaryText: target || undefined,
      showInputPreview: false,
    };
  }

  if (key === "recall") {
    const query =
      toPlainText(input.about) ||
      toPlainText(input.id) ||
      toPlainText(input.query) ||
      toPlainText(input.turnId);
    return {
      ...defaultStrategy,
      Icon: BookOpenText,
      title: "recall",
      secondaryText: query || undefined,
      showInputPreview: false,
    };
  }

  if (key === "wait") {
    const reason = toPlainText(metadata.reason);
    const waited = typeof metadata.waitedMs === "number" ? formatWallTime(metadata.waitedMs) : "";
    const summary =
      reason === "timeout" && waited
        ? `${t("Timed out")} (${waited})`
        : reason || toPlainText(input.taskId);
    return {
      ...defaultStrategy,
      Icon: Clock3,
      title: "wait",
      secondaryText: summary || undefined,
      details: waited ? [{ label: t("Duration"), value: waited }] : [],
      showInputPreview: false,
    };
  }

  if (key === "request_resource_access") {
    const mode = toPlainText(input.mode);
    const reason = toPlainText(input.reason);
    return {
      ...defaultStrategy,
      Icon: Folder,
      title: "request_resource_access",
      secondaryText: [mode, displayPath].filter(Boolean).join(" · ") || undefined,
      details: reason ? [{ label: "Reason", value: reason }] : [],
      showInputPreview: false,
    };
  }

  if (key === "browser") {
    return {
      ...defaultStrategy,
      Icon: PanelsTopLeft,
      title: "browser",
      secondaryText:
        [toPlainText(input.action), toPlainText(input.url)].filter(Boolean).join(" · ") ||
        defaultStrategy.secondaryText,
      showInputPreview: false,
    };
  }

  if (key === "generate_image") {
    const semantic: ToolOutputContent | null = includeOutput
      ? buildSemanticOutputContent(state.outputValue)
      : null;
    return {
      ...defaultStrategy,
      Icon: Image,
      title: "generate_image",
      secondaryText: compactText(input.prompt) || defaultStrategy.secondaryText,
      showInputPreview: false,
      outputContent: !includeOutput
        ? EMPTY_TOOL_OUTPUT
        : (semantic ?? defaultStrategy.outputContent),
    };
  }

  if (key === "plugin" || key === "schedule" || key === "events" || key === "settings") {
    const action = toPlainText(input.action) || toPlainText(input.op);
    const target = toPlainText(input.name) || toPlainText(input.id) || toPlainText(input.key);
    return {
      ...defaultStrategy,
      Icon: key === "plugin" ? Plug : key === "schedule" ? Clock3 : Wrench,
      title: action ? `${key} · ${action}` : key,
      secondaryText: target || undefined,
      showInputPreview: false,
    };
  }

  return defaultStrategy;
}
