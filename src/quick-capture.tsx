import { createRoot } from "react-dom/client";
import { QuickCaptureApp } from "@/features/quick-capture/QuickCaptureApp";
import "@/styles/theme.css";

createRoot(document.getElementById("root")!).render(<QuickCaptureApp />);
