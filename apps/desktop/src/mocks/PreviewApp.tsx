import { FlaskConical } from "lucide-react";
import { DropdownMenu } from "radix-ui";
import { useMemo, useState } from "react";
import { App } from "../App";
import { Button } from "../components/ui/button";
import {
  createMockSource,
  PREVIEW_SCENARIOS,
  SCENARIO_LABEL,
  type PreviewScenario,
} from "./mockSource";

/**
 * Composition root used until the event engine is connected: renders the real app with the
 * preview data source plus a switcher for reviewing loading/empty/disconnected/error states.
 */
export function PreviewApp() {
  const [scenario, setScenario] = useState<PreviewScenario>("live");
  const source = useMemo(() => createMockSource(scenario), [scenario]);
  return (
    <App
      source={source}
      previewControls={<ScenarioMenu value={scenario} onChange={setScenario} />}
    />
  );
}

function ScenarioMenu({
  value,
  onChange,
}: {
  value: PreviewScenario;
  onChange: (value: PreviewScenario) => void;
}) {
  return (
    <DropdownMenu.Root>
      <DropdownMenu.Trigger asChild>
        <Button variant="ghost" size="sm" aria-label={`Preview state: ${SCENARIO_LABEL[value]}`}>
          <FlaskConical aria-hidden="true" />
          <span className="hidden sm:inline">
            <span className="text-subtle">Scenario:</span> {SCENARIO_LABEL[value]}
          </span>
        </Button>
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          align="end"
          sideOffset={6}
          className="z-50 min-w-52 rounded-xl border border-line-strong bg-elevated p-1 shadow-2xl shadow-black/50"
        >
          <DropdownMenu.Label className="px-2.5 py-1.5 text-[11px] font-medium tracking-wide text-subtle uppercase">
            Preview state
          </DropdownMenu.Label>
          <DropdownMenu.RadioGroup
            value={value}
            onValueChange={(next) => onChange(next as PreviewScenario)}
          >
            {PREVIEW_SCENARIOS.map((scenario) => (
              <DropdownMenu.RadioItem
                key={scenario}
                value={scenario}
                className="flex cursor-pointer items-center gap-2 rounded-lg px-2.5 py-1.5 text-sm text-muted outline-none data-[highlighted]:bg-white/[0.06] data-[highlighted]:text-fg data-[state=checked]:text-fg"
              >
                <span className="grid size-3 place-items-center">
                  <DropdownMenu.ItemIndicator>
                    <span className="block size-1.5 rounded-full bg-accent-strong" />
                  </DropdownMenu.ItemIndicator>
                </span>
                {SCENARIO_LABEL[scenario]}
              </DropdownMenu.RadioItem>
            ))}
          </DropdownMenu.RadioGroup>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}
