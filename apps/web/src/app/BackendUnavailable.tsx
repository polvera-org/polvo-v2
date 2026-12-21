import { WelcomeFrame } from "../domains/onboarding/WelcomeFrame";

export function BackendUnavailable() {
  return (
    <WelcomeFrame
      title="Start the Polvo server"
      lead={
        <>
          This page needs the local Polvo service. Run <code>polvo</code>, then
          reload.
        </>
      }
    />
  );
}
