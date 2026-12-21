import "./brand.css";

/** The octopus and one line of status, while the app connects or loads. index.html paints the same markup first. */
export function LoadingScreen({ status }: { status: string }) {
  return (
    <main className="loading-screen" role="status">
      <img className="brand-mark" src="/polvo.svg" alt="" />
      <p>{status}</p>
    </main>
  );
}
