import { mount } from "nsh";
import { isAvailable } from "nsh/desktop";
import { DesktopWindow } from "./src/desktop/DesktopWindow";
import { MobileHome } from "./src/mobile/MobileHome";

mount(() => isAvailable ? <DesktopWindow /> : <MobileHome />);
