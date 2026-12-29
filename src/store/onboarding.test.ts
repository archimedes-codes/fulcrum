import { beforeEach, expect, it } from "vitest";
import { useOnboarding } from "./onboarding";

beforeEach(() => {
  localStorage.clear();
  useOnboarding.setState({
    completed: false,
    open: false,
    autoOpenArmed: true,
  });
});

it("resumes after adding a provider and clears progress on finish", () => {
  const wizard = useOnboarding.getState();
  wizard.autoStart(false);
  wizard.setStep(2);
  expect(localStorage.getItem("fulcrum:onboarding:step:v1")).toBe("model");
  useOnboarding.setState({ open: false, step: 0 });
  wizard.autoStart(true);
  expect(useOnboarding.getState()).toMatchObject({ open: true, step: 2 });
  wizard.dismiss();
  expect(localStorage.getItem("fulcrum:onboarding:step:v1")).toBeNull();
  wizard.autoStart(true);
  expect(useOnboarding.getState().open).toBe(false);
});

it("leaves existing installs alone unless explicitly restarted", () => {
  const wizard = useOnboarding.getState();
  wizard.autoStart(true);
  expect(useOnboarding.getState()).toMatchObject({
    open: false,
    completed: true,
  });
  wizard.start(0);
  expect(useOnboarding.getState()).toMatchObject({ open: true, step: 0 });
});

it("remembers choosing mail-only setup through a restart", () => {
  const wizard = useOnboarding.getState();
  wizard.autoStart(false);
  wizard.setStep(4, true);
  useOnboarding.setState({ open: false, skipAI: false });
  wizard.autoStart(true);
  expect(useOnboarding.getState()).toMatchObject({ step: 4, skipAI: true });
  wizard.setStep(2);
  expect(useOnboarding.getState().skipAI).toBe(true);
  wizard.setStep(3, false);
  expect(useOnboarding.getState().skipAI).toBe(false);
});
