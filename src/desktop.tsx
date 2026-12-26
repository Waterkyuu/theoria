import { mount, resource, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Desktop } from "theoria-native";
import { Action, Caption, Heading } from "./components/ui/controls";
import { notice, notify } from "./stores/desktop";
import { tr } from "./utils/i18n";
import { loadPreferences } from "./pages/settings/index";
import { Shell } from "./components/shell";
import { Screen } from "./routers/index";

/**
 * Headless tests request an isolated profile before any native service starts.
 *
 * @example
 * mountDesktop("persistent")
 */
const mountDesktop = (profile: "persistent" | "temporary") => {
	const App = () => {
		const ready = resource(async () => {
			await loadPreferences();
			await Desktop.open(profile === "temporary");
			return true;
		});
		return (
			<View class="flex-1 bg-background text-foreground">
				<If
					when={ready()}
					else={
						<View class="flex-1 items-center justify-center gap-3">
							<Heading title="Theoria" />
							<If
								when={ready.error()}
								else={
									<Caption
										text={tr("Opening local workspace…", "正在打开本地工作区…")}
									/>
								}
							>
								<Caption text={String(ready.error())} />
								<Action
									label={tr("Retry", "重试")}
									onPress={() => ready.refetch()}
								/>
							</If>
						</View>
					}
				>
					<Shell>
						<View class="flex-1 min-w-0">
							<If when={notice()}>
								<View class="flex-row items-center gap-3 bg-muted p-2">
									<Text class="flex-1 text-sm">{notice()}</Text>
									<Action
										label={tr("Dismiss", "关闭")}
										onPress={() => notify("")}
									/>
								</View>
							</If>
							{Screen()}
						</View>
					</Shell>
				</If>
			</View>
		);
	};

	mount(() => (
		<Window
			id="main"
			title="Theoria"
			restoreBounds
			defaultSize={{ width: 1120, height: 720 }}
			minSize={{ width: 840, height: 600 }}
			titleBar={{
				style: "hidden",
				height: 44,
				controlsOffset: { x: 14, y: 20 },
			}}
		>
			{App}
		</Window>
	));
};

export { mountDesktop };
