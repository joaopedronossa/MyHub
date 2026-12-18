import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import App from "@/App";
import * as ipc from "@/lib/tauri";
import { useUIStore, type Page } from "@/stores/uiStore";

function start(page: Page = "midia") {
  useUIStore.setState({ ...useUIStore.getInitialState(), page });
  render(<App />);
  return userEvent.setup();
}

afterEach(async () => {
  vi.restoreAllMocks();
  for (const item of await ipc.listMedia()) await ipc.deleteMedia(item.id);
});

const button = (name: string) => screen.getByRole("button", { name });
const syncedAt = "2026-05-02T15:00:00Z";
const summary = { username: "joao", fetchedCount: 12, insertedCount: 3, updatedCount: 9, syncedAt };

it("busca na Open Library por Enter e adiciona autor, páginas e referências com um clique", async () => {
  const hit = {
    title: "Duna", author: "Frank Herbert", pages: 320, year: 1965, externalId: "OL1W",
    coverUrl: "https://covers.openlibrary.org/b/id/1-M.jpg", externalUrl: "https://openlibrary.org/works/OL1W",
  };
  const search = vi.spyOn(ipc, "searchBooks").mockResolvedValue([hit]);
  const create = vi.spyOn(ipc, "createMedia");
  const user = start();
  await user.type(screen.getByRole("searchbox"), " Duna {Enter}");
  expect(search).toHaveBeenCalledWith("Duna");
  const results = within(await screen.findByRole("list", { name: "Resultados da busca" }));
  expect(results.getByText("1965 · 320 pág")).toBeVisible();
  await user.click(results.getByRole("button", { name: "Adicionar" }));
  expect(await results.findByText("Já na biblioteca")).toBeVisible();
  expect(create).toHaveBeenCalledWith({
    kind: "book", title: "Duna", creator: hit.author, progressTotal: 320, status: "active",
    externalId: hit.externalId, coverUrl: hit.coverUrl, externalUrl: hit.externalUrl, year: 1965,
  });
  await user.click(button("Fechar resultados"));
  const card = screen.getByRole("article", { name: "Duna" });
  const img = card.querySelector("img")!;
  expect(img).toHaveAttribute("loading", "lazy");
  fireEvent.error(img);
  expect(within(card).getByText("D")).toBeVisible();
});

it("adiciona manualmente, avança até o total do livro e filtra os lidos", async () => {
  const advance = vi.spyOn(ipc, "advanceMediaProgress");
  const user = start();
  await user.click(button("Adicionar manualmente"));
  await user.type(screen.getByLabelText("Título"), "Contos");
  await user.type(screen.getByLabelText("Total de páginas"), "30");
  await user.click(button("Salvar"));
  const [book] = await ipc.listMedia();
  await user.click(await screen.findByRole("button", { name: "+10 pág" }));
  expect(advance).toHaveBeenCalledWith(book.id, { deltaPages: 10 });
  expect(await screen.findByText("10 / 30 · 33%")).toBeVisible();
  await user.click(button("+25 pág"));
  expect(await screen.findByText("30 / 30 · 100%")).toBeVisible();
  await user.click(button("Lendo"));
  expect(screen.getByText("Nenhum item neste filtro.")).toBeVisible();
  await user.click(button("Lidos"));
  expect(screen.getByText("Contos")).toBeVisible();
});

it("adiciona do TVMaze à fila e avança episódio e temporada", async () => {
  const search = vi.spyOn(ipc, "searchSeries").mockResolvedValue([{
    title: "Dark", externalId: "42", creator: "Netflix", year: 2017, coverUrl: null, externalUrl: null,
  }]);
  const advance = vi.spyOn(ipc, "advanceMediaProgress");
  const user = start();
  await user.click(button("Séries"));
  await user.type(screen.getByRole("searchbox"), "Dark");
  await user.click(within(screen.getByRole("search")).getByRole("button", { name: "Buscar" }));
  expect(search).toHaveBeenCalledWith("Dark");
  await user.selectOptions(await screen.findByLabelText("Adicionar como"), "queue");
  await user.click(button("Adicionar"));
  await screen.findByText("Já na biblioteca");
  const [series] = await ipc.listMedia();
  expect(series).toMatchObject({ kind: "series", creator: "Netflix", status: "queue" });
  await user.click(button("+1 ep"));
  expect(advance).toHaveBeenCalledWith(series.id, { deltaEpisodes: 1 });
  expect(await screen.findByText("T1 · E01")).toBeVisible();
  await user.click(button("Próx. temp"));
  expect(advance).toHaveBeenCalledWith(series.id, { nextSeason: true });
  expect(await screen.findByText("T2 · E01")).toBeVisible();
});

it("limpa campos opcionais com null e só exclui após a confirmação", async () => {
  const book = await ipc.createMedia({
    kind: "book", title: "Livro", creator: "Autor", year: 1998, rating: 4, progressTotal: 100,
    coverUrl: "https://covers.openlibrary.org/b/id/2-M.jpg",
  });
  const update = vi.spyOn(ipc, "updateMedia");
  const remove = vi.spyOn(ipc, "deleteMedia");
  const user = start();
  await user.click(await screen.findByRole("button", { name: "Editar" }));
  for (const name of ["Autor", "Ano", "Nota (0 a 5)", "Total de páginas", "URL da capa"]) {
    await user.clear(screen.getByLabelText(name));
  }
  await user.selectOptions(screen.getByLabelText("Status"), "paused");
  await user.click(button("Salvar"));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(update).toHaveBeenCalledWith(book.id, expect.objectContaining({
    creator: null, year: null, rating: null, progressTotal: null, coverUrl: null, status: "paused",
  }));
  await user.click(button("Editar"));
  await user.click(button("Excluir"));
  expect(remove).not.toHaveBeenCalled();
  await user.click(button("Confirmar exclusão"));
  expect(await screen.findByText("Nenhum livro na biblioteca.")).toBeVisible();
  expect(remove).toHaveBeenCalledWith(book.id);
});

it("sincroniza filmes pelo usuário e mantém o último resultado local após erro de rede", async () => {
  const sync = vi.spyOn(ipc, "syncLetterboxd").mockImplementationOnce(async () => {
    await ipc.createMedia({ kind: "movie", title: "Central do Brasil", status: "done" });
    return summary;
  }).mockRejectedValueOnce(new Error("offline"));
  const user = start();
  await user.click(button("Filmes"));
  await user.type(screen.getByLabelText("Usuário do Letterboxd"), " joao ");
  await user.click(button("Sincronizar"));
  expect(sync).toHaveBeenCalledWith("joao");
  expect(await screen.findByText("Central do Brasil")).toBeVisible();
  expect(await screen.findByText(/filmes sincronizados/)).toHaveTextContent("12 filmes sincronizados (3 novos)");
  await user.click(button("Sincronizar"));
  expect(await screen.findByRole("alert")).toHaveTextContent("Sua biblioteca foi preservada.");
  expect(screen.getByText("Central do Brasil")).toBeVisible();
});

it("reutiliza a configuração do Letterboxd em Ajustes e em Filmes", async () => {
  const settings: Record<string, unknown> = { "integrations.letterboxd.username": "anterior" };
  vi.spyOn(ipc, "listSettings").mockImplementation(async () => ({ ...settings }));
  const sync = vi.spyOn(ipc, "syncLetterboxd").mockImplementation(async (username) => {
    settings["integrations.letterboxd.username"] = username;
    settings["integrations.letterboxd.lastSyncedAt"] = syncedAt;
    return summary;
  });
  const user = start("ajustes");
  const field = await screen.findByDisplayValue("anterior");
  await user.clear(field);
  await user.type(field, "joao");
  await user.click(button("Sincronizar agora"));
  expect(sync).toHaveBeenCalledWith("joao");
  expect(await screen.findByText(/filmes sincronizados/)).toBeVisible();
  await user.click(button("Mídia"));
  await user.click(button("Filmes"));
  expect(await screen.findByDisplayValue("joao")).toBeVisible();
  expect(screen.getByText(/Última sincronização/)).toHaveTextContent("02/05/2026");
});

it("avança livro e série pelo painel e mostra nota, data e rewatch do Letterboxd", async () => {
  const book = await ipc.createMedia({ kind: "book", title: "Duna", status: "active", progressCurrent: 120, progressTotal: 320 });
  const series = await ipc.createMedia({ kind: "series", title: "Dark", status: "active", progressCurrent: 5, seasonCurrent: 2 });
  const movie = await ipc.createMedia({
    kind: "movie", title: "Ainda Estou Aqui", status: "done", year: 2024, rating: 4.5, rewatch: true, watchedAt: syncedAt,
  });
  const getNow = ipc.getMediaNow;
  vi.spyOn(ipc, "getMediaNow").mockImplementation(async () => ({
    ...await getNow(), movie: { ...movie, source: "letterboxd" },
  }));
  const advance = vi.spyOn(ipc, "advanceMediaProgress");
  const user = start("inicio");
  const card = within(screen.getByRole("region", { name: "Mídia Agora" }));
  expect(await card.findByText("120 / 320 · 38%")).toBeVisible();
  await user.click(button("+10 pág"));
  expect(advance).toHaveBeenCalledWith(book.id, { deltaPages: 10 });
  expect(await card.findByText("130 / 320 · 41%")).toBeVisible();
  await user.click(button("Série"));
  expect(card.getByText("T2 · E05")).toBeVisible();
  await user.click(button("+1 ep"));
  expect(advance).toHaveBeenCalledWith(series.id, { deltaEpisodes: 1 });
  expect(await card.findByText("T2 · E06")).toBeVisible();
  await user.click(button("Filme"));
  for (const text of ["Ainda Estou Aqui", "2024", "4,5 / 5", "Rewatch"]) expect(card.getByText(text)).toBeVisible();
  expect(card.getByText("02/05/2026")).toHaveAttribute("datetime", movie.watchedAt);
  await user.click(button("Abrir mídia"));
  expect(button("Filmes")).toHaveAttribute("aria-pressed", "true");
});

it("registra um filme manual com nota zero, data e rewatch e permite limpar a data", async () => {
  const user = start();
  await user.click(button("Filmes"));
  await user.click(button("Adicionar filme manualmente"));
  await user.type(screen.getByLabelText("Título"), "O Som ao Redor");
  await user.type(screen.getByLabelText("Ano"), "2012");
  await user.type(screen.getByLabelText("Nota (0 a 5)"), "0");
  fireEvent.change(screen.getByLabelText("Assistido em"), { target: { value: "2026-05-02" } });
  await user.click(screen.getByLabelText("Rewatch"));
  await user.click(button("Salvar"));
  const card = within(await screen.findByRole("article", { name: "O Som ao Redor" }));
  for (const text of ["Manual", "Assistido", "0 / 5", "Rewatch", "02/05/2026"]) expect(card.getByText(text)).toBeVisible();
  await user.click(button("Editar"));
  await user.clear(screen.getByLabelText("Assistido em"));
  await user.click(button("Salvar"));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(await ipc.listMedia()).toMatchObject([{ watchedAt: null, rating: 0, year: 2012, rewatch: true }]);
});

it("mantém o cadastro manual de séries acessível quando a busca falha", async () => {
  vi.spyOn(ipc, "searchSeries").mockRejectedValueOnce(new Error("offline"));
  const user = start();
  await user.click(button("Séries"));
  await user.type(screen.getByRole("searchbox"), "Dark{Enter}");
  expect(await screen.findByRole("alert")).toHaveTextContent("adicionar manualmente");
  await user.click(button("Adicionar manualmente"));
  await user.type(screen.getByLabelText("Título"), "Dark{Enter}");
  expect(await screen.findByText("T1 · E00")).toBeVisible();
  await user.click(button("Música"));
  expect(await screen.findByRole("button", { name: "Conectar Spotify" })).toBeVisible();
});
