import "@testing-library/jest-dom/vitest";

// O jsdom não implementa os métodos modais do HTMLDialogElement.
if (!HTMLDialogElement.prototype.showModal) {
  HTMLDialogElement.prototype.showModal = function () { this.open = true; };
  HTMLDialogElement.prototype.close = function () { this.open = false; };
}
