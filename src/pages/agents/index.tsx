import { Header } from "~/components/ui/controls";
import { t } from "nsh/i18n";

/**
 * Keep the reserved route separate from the floating environment inspector.
 */
const Agents = () => {
	return <Header title={t("sidebar.agents")} />;
};

export { Agents };
