import type { WebshellNotification } from "../notifications-api";
import { escapeHtml } from "../utils";
import { renderNotificationItemView } from "./item-view";
import { renderNotificationModalView } from "./modal-view";
import type { Translate } from "./presenter";

export type NotificationDomElements = {
  notificationsMenu: HTMLElement;
  notificationsButton: HTMLButtonElement;
  notificationsShell: HTMLElement;
  notificationCount: HTMLElement;
  notificationList: HTMLElement;
  notificationModal: HTMLElement;
  notificationModalBody: HTMLElement;
};

export type NotificationDomOptions = {
  elements: NotificationDomElements;
  prepareOverlay: () => void;
  focusTerminal: () => void;
  updateIcons: (root: HTMLElement) => void;
};

export function createNotificationDom(options: NotificationDomOptions) {
  let activeModalId = "";
  let modalOpener: HTMLElement | undefined;
  let lastList = "";
  let lastModal = "";
  const elements = options.elements;

  function render(notifications: WebshellNotification[], tr: Translate, locale: string) {
    const hasNotifications = notifications.length > 0;
    const unreadCount = notifications.filter((notification) => notification.state === "unread").length;
    const focused = document.activeElement;
    const focusedAction = focused instanceof HTMLElement && elements.notificationList.contains(focused) ? focused : undefined;
    const returnToTerminal = !hasNotifications && elements.notificationsShell.contains(focused);
    elements.notificationsShell.hidden = !hasNotifications;
    if (!hasNotifications) {
      closeMenu();
      if (returnToTerminal) options.focusTerminal();
    }
    elements.notificationCount.hidden = unreadCount === 0;
    elements.notificationCount.textContent = unreadCount === 0 ? "" : unreadCount > 9 ? "9+" : String(unreadCount);
    elements.notificationsButton.classList.toggle("has-unread", unreadCount > 0);
    const list = notifications.length
      ? notifications.map((notification) => renderNotificationItemView(notification, tr, locale)).join("")
      : `<p class="notification-empty">${escapeHtml(tr("status.noNotifications"))}</p>`;
    if (list !== lastList) {
      lastList = list;
      elements.notificationList.innerHTML = list;
      options.updateIcons(elements.notificationList);
      if (focusedAction && hasNotifications && !elements.notificationsMenu.hidden) {
        const actions = Array.from(elements.notificationList.querySelectorAll<HTMLElement>("[data-notification-id]:not([hidden])"));
        const next = actions.find(item => item.dataset.notificationId === focusedAction.dataset.notificationId
          && item.dataset.notificationCommand === focusedAction.dataset.notificationCommand
          && item.dataset.notificationAction === focusedAction.dataset.notificationAction)
          ?? actions.find(item => item.dataset.notificationId === focusedAction.dataset.notificationId)
          ?? actions[0];
        next?.focus({ preventScroll: true });
      }
    }
    if (activeModalId) {
      const modalNotification = notifications.find((notification) => notification.id === activeModalId);
      if (modalNotification && modalNotification.state !== "dismissed") {
        renderModal(modalNotification, tr);
      } else {
        closeModal();
      }
    }
  }

  function renderModal(notification: WebshellNotification, tr: Translate) {
    const html = renderNotificationModalView(notification, tr);
    if (activeModalId === notification.id && html === lastModal) return;
    if (!activeModalId) {
      const focused = document.activeElement;
      modalOpener = focused instanceof HTMLElement && focused !== document.body ? focused : undefined;
      options.prepareOverlay();
    }
    activeModalId = notification.id;
    lastModal = html;
    elements.notificationModalBody.innerHTML = html;
    elements.notificationModal.hidden = false;
    options.updateIcons(elements.notificationModalBody);
    elements.notificationModalBody.querySelector("button")?.focus({ preventScroll: true });
  }

  elements.notificationModal.addEventListener("keydown", event => {
    if (!activeModalId || event.key !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    closeModal();
  });

  function closeModal() {
    const wasOpen = Boolean(activeModalId);
    activeModalId = "";
    lastModal = "";
    elements.notificationModal.hidden = true;
    elements.notificationModalBody.replaceChildren();
    if (!wasOpen) return;
    if (modalOpener?.isConnected && modalOpener.checkVisibility()) modalOpener.focus({ preventScroll: true });
    if (document.activeElement === document.body) options.focusTerminal();
    modalOpener = undefined;
  }

  function closeMenu() {
    const returnToButton = !elements.notificationsMenu.hidden && !elements.notificationsShell.hidden
      && elements.notificationsMenu.contains(document.activeElement);
    elements.notificationsMenu.hidden = true;
    elements.notificationsButton.setAttribute("aria-expanded", "false");
    if (returnToButton) elements.notificationsButton.focus({ preventScroll: true });
  }

  function activeNotificationModalId(): string {
    return activeModalId;
  }

  return {
    render,
    renderModal,
    closeModal,
    closeMenu,
    activeNotificationModalId,
  };
}
