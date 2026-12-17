import type { CreateTaskInput } from "@/lib/tauri";

type ParsedQuickTask = Pick<CreateTaskInput, "title" | "context" | "priority" | "subject" | "kind">;

// Espelha split_whitespace e char::is_alphanumeric de db/quick_capture.rs.
export function parseQuickTask(raw: string): ParsedQuickTask {
  const task: ParsedQuickTask = { title: "" };
  const words = [];
  for (const word of raw.match(/\P{White_Space}+/gu) ?? []) {
    const token = word.toLowerCase();
    const value = token.slice(1);
    if (token.startsWith("@") && (value === "faculdade" || value === "trabalho" || value === "pessoal")) {
      task.context = value;
    } else if (token === "!média") {
      task.priority = "media";
    } else if (token.startsWith("!") && (value === "alta" || value === "media" || value === "baixa")) {
      task.priority = value;
    } else if (token.startsWith("/") && (value === "tarefa" || value === "prova" || value === "entrega")) {
      task.kind = value;
    } else if (/^#[\p{Alphabetic}\p{Number}_-]+$/u.test(word)) {
      task.subject = word.slice(1);
    } else {
      words.push(word);
    }
  }
  task.title = words.join(" ");
  return task;
}
