import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { listen } from "@tauri-apps/api/event";
import { hideQuickCapture, isTauriRuntime, quickCaptureSubmit } from "@/lib/tauri";
import { QuickCaptureApp } from "./QuickCaptureApp";

vi.mock("@/lib/tauri");
vi.mock("@tauri-apps/api/event");

beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(isTauriRuntime).mockReturnValue(true);
  vi.mocked(listen).mockResolvedValue(vi.fn());
  vi.mocked(hideQuickCapture).mockResolvedValue(null);
});

it("mostra os chips reais, envia o texto original com Enter e oculta a janela", async () => {
  const user = userEvent.setup();
  render(<QuickCaptureApp />);
  const input = screen.getByRole("textbox");
  expect(input).toHaveFocus();
  expect(screen.getByText(/Dica:/)).toBeVisible();
  const text = "Revisar @faculdade !alta #cálculo-1 /prova";
  await user.keyboard(text);
  for (const label of ["Faculdade", "Alta", "#cálculo-1", "Prova"]) expect(screen.getByText(label)).toBeVisible();
  await user.keyboard("{Enter}");
  expect(quickCaptureSubmit).toHaveBeenCalledExactlyOnceWith({ mode: "task", text });
  expect(hideQuickCapture).toHaveBeenCalledTimes(1);
  expect(input).toHaveValue("");
});

it("troca com Alt+1/2/3 ou clique e mantém os prefixos literais em notas e eventos", async () => {
  const user = userEvent.setup();
  render(<QuickCaptureApp />);
  await user.click(screen.getByRole("button", { name: "Evento" }));
  expect(screen.getByRole("textbox", { name: "Evento" })).toHaveFocus();
  await user.keyboard("{Alt>}1{/Alt}");
  expect(screen.getByRole("button", { name: "Tarefa", pressed: true })).toBeVisible();
  await user.keyboard("{Alt>}2{/Alt}");
  expect(screen.getByText(/Salva direto no Brain Dump/)).toBeVisible();
  await user.keyboard("!alta{Enter}");
  expect(quickCaptureSubmit).toHaveBeenCalledWith({ mode: "note", text: "!alta" });
  await user.keyboard("{Alt>}3{/Alt}");
  expect(screen.getByText(/próxima hora cheia/)).toBeVisible();
  await user.keyboard("Aula #cálculo{Enter}");
  expect(quickCaptureSubmit).toHaveBeenLastCalledWith({ mode: "event", text: "Aula #cálculo" });
  expect(hideQuickCapture).toHaveBeenCalledTimes(2);
});

it("orienta sobre títulos vazios e Esc fecha sem salvar", async () => {
  const user = userEvent.setup();
  render(<QuickCaptureApp />);
  await user.keyboard("{Enter}");
  expect(screen.getByText(/Inclua um título/)).toBeVisible();
  await user.keyboard("@faculdade !média /entrega{Enter}");
  expect(screen.getByText(/Inclua um título/)).toBeVisible();
  expect(hideQuickCapture).not.toHaveBeenCalled();
  await user.keyboard("{Escape}");
  expect(screen.queryByText(/Inclua um título/)).toBeNull();
  expect(hideQuickCapture).toHaveBeenCalledTimes(1);
  expect(quickCaptureSubmit).not.toHaveBeenCalled();
});

it("recupera o foco pela janela e pelo evento Tauri e cancela a inscrição", async () => {
  const stop = vi.fn();
  vi.mocked(listen).mockResolvedValue(stop);
  const { unmount } = render(<QuickCaptureApp />);
  const input = screen.getByRole("textbox");
  input.blur();
  fireEvent.focus(window);
  expect(input).toHaveFocus();
  input.blur();
  expect(listen).toHaveBeenCalledWith("myhub://quick-capture-opened", expect.any(Function));
  vi.mocked(listen).mock.calls[0][1]({ event: "myhub://quick-capture-opened", payload: null, id: 1 });
  expect(input).toHaveFocus();
  unmount();
  await waitFor(() => expect(stop).toHaveBeenCalledOnce());
});

it("preserva o texto após falha e confirma o sucesso na prévia", async () => {
  vi.mocked(isTauriRuntime).mockReturnValue(false);
  vi.mocked(quickCaptureSubmit).mockRejectedValueOnce(new Error());
  const user = userEvent.setup();
  render(<QuickCaptureApp />);
  await user.keyboard("Revisar{Enter}");
  expect(screen.getByRole("textbox")).toHaveValue("Revisar");
  expect(screen.getByText(/Seu texto continua aqui/)).toBeVisible();
  expect(hideQuickCapture).not.toHaveBeenCalled();
  await user.keyboard("{Enter}");
  expect(screen.getByText("Salvo.")).toBeVisible();
  expect(listen).not.toHaveBeenCalled();
});
