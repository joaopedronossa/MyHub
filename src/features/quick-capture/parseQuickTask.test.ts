import { parseQuickTask } from "./parseQuickTask";

it("reconhece tokens em qualquer posição e preserva maiúsculas e acentos da disciplina", () => {
  expect(parseQuickTask("  /PROVA Revisar\t@Faculdade #Cálculo_1-Á !MÉDIA\nlimites  ")).toEqual({
    title: "Revisar limites", context: "faculdade", subject: "Cálculo_1-Á", priority: "media", kind: "prova",
  });
});

it("considera o último token de cada categoria", () => {
  expect(parseQuickTask("@pessoal #A !alta /tarefa Enviar @trabalho !baixa #B /entrega")).toEqual({
    title: "Enviar", context: "trabalho", subject: "B", priority: "baixa", kind: "entrega",
  });
});

it("mantém tokens inválidos, pontuação e prefixos embutidos no título", () => {
  const title = "a@trabalho @casa !média! !álta /exame # #tag. #a/b ##a #🌿";
  expect(parseQuickTask(title)).toEqual({ title });
});

it("aceita média sem acento e retorna título vazio se só houver tokens ou espaços", () => {
  expect(parseQuickTask("@pessoal !media /tarefa")).toEqual({
    title: "", context: "pessoal", priority: "media", kind: "tarefa",
  });
  expect(parseQuickTask("  ")).toEqual({ title: "" });
});
