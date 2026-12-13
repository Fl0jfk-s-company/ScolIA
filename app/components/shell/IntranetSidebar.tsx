"use client";

import { useMemo, useState } from "react";
import Image from "next/image";
import Link from "@/app/components/ui/AppLink";
import { usePathname } from "next/navigation";
import { useAppUser, useSessionUser } from "@/app/hooks/useAppUser";
import { useAdminBootstrap } from "@/app/contexts/admin-bootstrap";
import { useData } from "@/app/contexts/data";
import { useIsOrgAdmin } from "@/app/hooks/useIsOrgAdmin";
import { useSignOutWithPortalReset } from "@/app/hooks/useSignOutWithPortalReset";
import AccountSecurityDialog from "@/app/components/Header/AccountSecurityDialog";
import GlobalEleveSearch from "@/app/components/shell/GlobalEleveSearch";
import GlobalDocsDropZone from "@/app/components/shell/GlobalDocsDropZone";
import SidebarScoliaBlock from "@/app/components/shell/SidebarScoliaBlock";
import AnnuaireAppel from "@/app/components/shell/AnnuaireAppel";
import { peutUtiliserAnnuaireAppel } from "@/app/lib/annuaire-appel-acces";
import { useEleveDossierModal } from "@/app/components/shell/EleveDossierModalProvider";
import { QuickLinkIcon } from "@/app/components/Dashboard/ExternalQuickLinks";
import DashboardWeather from "@/app/components/Dashboard/DashboardWeather";
import DashboardTodayNews from "@/app/components/Dashboard/DashboardTodayNews";
import DashboardGlobalNotifications from "@/app/components/Dashboard/DashboardGlobalNotifications";
import NotificationCountBadge from "@/app/components/Dashboard/NotificationCountBadge";
import { useMessagingConversations, useMessagingStream } from "@/app/components/messaging/useMessagingData";
import { useDashboardSignals } from "@/app/hooks/useDashboardSignals";
import { DASHBOARD_PILLARS, pillarHasVisibleModules } from "@/app/lib/dashboard-pillars";
import { dashboardPillarBadgeProps } from "@/app/lib/dashboard-signals-display";
import { toDashboardQuickLinks } from "@/app/lib/dashboard-quick-links";
import {
  hasGlobalAdminRole,
  intranetRolesFromMetadata,
  rolesFromUserLike,
} from "@/app/lib/intranet-roles";
import { resolveEstablishmentLogoHomeHref } from "@/app/lib/channel-access";
import Logo from "../../../public/Logo header.png";

const PILLAR_ICONS: Record<string, string> = {
  administratif: "📁",
  etablissement: "🏫",
  services: "🛠️",
  vie_scolaire: "📅",
  compta_rh: "💼",
  sante: "🩺",
};

type Props = {
  mobileOpen: boolean;
  onCloseMobile: () => void;
};

export default function IntranetSidebar({ mobileOpen, onCloseMobile }: Props) {
  const pathname = usePathname();
  const { isSignedIn, user, isLoaded } = useSessionUser();
  const { supervisionActive } = useAppUser();
  const { sitePublic: siteIdentity, loading: bootstrapLoading } = useAdminBootstrap();
  const data = useData();
  const isOrgAdmin = useIsOrgAdmin();
  const signOutWithPortalReset = useSignOutWithPortalReset();
  const { open: openEleveModal } = useEleveDossierModal();
  const [securityOpen, setSecurityOpen] = useState(false);
  const [profileOpen, setProfileOpen] = useState(false);

  const homeHref = resolveEstablishmentLogoHomeHref({
    isSignedIn: Boolean(isLoaded && isSignedIn),
    roles: rolesFromUserLike(user),
    orgAdmin: isOrgAdmin,
    platformAdmin: Boolean(user?.publicMetadata?.platform_admin),
    publicFallback: "/dashboard",
  });

  const logoAlt = siteIdentity?.shortName || siteIdentity?.name || "Établissement";
  const customLogoUrl = siteIdentity?.headerLogoUrl?.trim() || "";

  const userRoles = useMemo(() => {
    if (!user) return [];
    return intranetRolesFromMetadata(user.publicMetadata);
  }, [user]);

  const accessible = data.accessibleModuleIds;
  const canSeeModule = (moduleId: string) => {
    if (isOrgAdmin || hasGlobalAdminRole(userRoles)) return true;
    if (accessible) return accessible.has(moduleId);
    return true;
  };

  const visiblePillars = useMemo(() => {
    if (!isLoaded || !user || !data?.categories) return [];
    const categories = data.categories.filter((c) => c.moduleId !== "dashboard-week-sheet");
    return DASHBOARD_PILLARS.filter((p) =>
      pillarHasVisibleModules(p, categories, userRoles, {
        orgAdmin: isOrgAdmin || hasGlobalAdminRole(userRoles),
        accessibleModuleIds: data.accessibleModuleIds ?? undefined,
      }),
    );
  }, [isLoaded, user, data, userRoles, isOrgAdmin]);

  const quickLinks = useMemo(() => {
    if (!isLoaded || !isSignedIn || !user || !data?.externalQuickLinks) return [];
    const filtered = isOrgAdmin
      ? data.externalQuickLinks
      : data.externalQuickLinks.filter((l) =>
          (l.allowedRoles ?? []).some((r) => userRoles.includes(r)),
        );
    return toDashboardQuickLinks(filtered);
  }, [isLoaded, isSignedIn, user, data, isOrgAdmin, userRoles]);

  // Messagerie / salons privés : masqués en supervision (compte acteur, pas la cible).
  const showMessagerie = !supervisionActive && canSeeModule("messagerie");
  const showChannels = !supervisionActive && canSeeModule("channels");
  const showOcr = canSeeModule("agent-ia-ocr");
  // « Qui appeler ? » : personnel sauf professeurs (la route revérifie).
  const showAnnuaireAppel = Boolean(
    isLoaded && isSignedIn && !supervisionActive && peutUtiliserAnnuaireAppel(userRoles),
  );

  const messagingEnabled = Boolean(
    isLoaded && isSignedIn && user && !supervisionActive && (showMessagerie || showChannels),
  );
  const { totalUnread, refresh: refreshMessaging } = useMessagingConversations(messagingEnabled);
  useMessagingStream({
    enabled: messagingEnabled,
    onEvent: (ev) => {
      if (
        ev.type === "message" ||
        ev.type === "conversation_updated" ||
        ev.type === "read"
      ) {
        void refreshMessaging();
      }
    },
    onFallbackPoll: () => void refreshMessaging(),
  });

  const {
    todayNews,
    hasCurrentWeek,
    notifications,
    shortcuts: dashShortcuts,
    sourceStatus,
    loading: newsLoading,
    refresh: refreshNews,
  } = useDashboardSignals();

  function navActive(href: string) {
    if (href === "/dashboard") {
      return pathname === "/dashboard" || pathname.startsWith("/dashboard/");
    }
    if (href === "/messagerie") {
      return (
        pathname === "/messagerie" ||
        pathname.startsWith("/messagerie/") ||
        pathname === "/channels" ||
        pathname.startsWith("/channels/")
      );
    }
    return pathname === href || pathname.startsWith(`${href}/`);
  }

  return (
    <>
      <button
        type="button"
        className={`fixed inset-0 z-40 bg-black/35 transition-opacity lg:hidden ${
          mobileOpen ? "opacity-100" : "pointer-events-none opacity-0"
        }`}
        aria-label="Fermer le menu"
        onClick={onCloseMobile}
      />

      <aside
        className={`fixed inset-y-0 left-0 z-50 flex w-[17.5rem] flex-col border-r border-black/6 bg-[#eceeea] transition-transform duration-300 print:!hidden ${
          mobileOpen ? "translate-x-0" : "-translate-x-full lg:translate-x-0"
        }`}
      >
        <div className="space-y-0 px-1.5 pb-0 pt-0">
          <div className="flex h-[5.25rem] items-center gap-1">
            <Link
              href={homeHref}
              onClick={onCloseMobile}
              className="flex h-full min-w-0 flex-1 items-center justify-start overflow-hidden transition hover:opacity-90"
              title={logoAlt}
              aria-label={logoAlt}
            >
              {!bootstrapLoading ? (
                customLogoUrl ? (
                  <Image
                    src={customLogoUrl}
                    alt={logoAlt}
                    width={180}
                    height={180}
                    unoptimized
                    className="h-[7.5rem] w-[7.5rem] max-w-none object-contain object-[left_55%]"
                  />
                ) : (
                  <Image
                    src={Logo}
                    alt={logoAlt}
                    width={180}
                    height={180}
                    className="h-[7.5rem] w-[7.5rem] max-w-none object-contain object-[left_55%]"
                  />
                )
              ) : null}
            </Link>
            <div className="flex h-full w-[4.75rem] shrink-0 items-center pr-0.5">
              <DashboardWeather compact />
            </div>
            <button
              type="button"
              className="inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-white/80 text-[var(--dash-ink)] shadow-sm lg:hidden"
              onClick={onCloseMobile}
              aria-label="Fermer le menu"
            >
              <svg
                xmlns="http://www.w3.org/2000/svg"
                fill="none"
                viewBox="0 0 24 24"
                strokeWidth={2}
                stroke="currentColor"
                className="h-4 w-4"
                aria-hidden
              >
                <path strokeLinecap="round" strokeLinejoin="round" d="M6 18 18 6M6 6l12 12" />
              </svg>
            </button>
          </div>

          <DashboardTodayNews
            variant="sidebar"
            items={todayNews}
            hasCurrentWeek={hasCurrentWeek}
            loading={newsLoading}
            onWeekSheetUpdated={refreshNews}
          />
        </div>

        <div className="space-y-2.5 px-2.5 pb-2">
          <GlobalEleveSearch
            onSelect={(id) => {
              openEleveModal(id);
              onCloseMobile();
            }}
          />
          <GlobalDocsDropZone onCloseMobile={onCloseMobile} ocrAvailable={showOcr} />
        </div>

        <nav className="flex-1 space-y-1.5 overflow-y-auto px-2.5 pb-2">
          <p className="px-3 pb-0.5 pt-0 text-[10px] font-semibold uppercase tracking-[0.16em] text-[var(--dash-mid)]">
            Espaces
          </p>
          <Link
            href="/dashboard"
            onClick={onCloseMobile}
            className={`flex items-center gap-2.5 rounded-2xl px-3 py-2 text-sm font-semibold transition ${
              navActive("/dashboard")
                ? "bg-[var(--dash-ink)] text-white shadow-sm"
                : "text-[var(--dash-ink)] hover:bg-white/70"
            }`}
          >
            <span aria-hidden>🏠</span>
            Accueil
          </Link>
          {visiblePillars.map((p) => {
            const active = navActive(p.href);
            const pillarBadge = dashboardPillarBadgeProps(
              p.id,
              notifications,
              dashShortcuts,
              sourceStatus,
              { compact: true },
            );
            const linkAria = pillarBadge?.unavailable
              ? `${p.title}, compteur indisponible`
              : pillarBadge?.partialUnavailable && pillarBadge.count
                ? `${p.title}, ${pillarBadge.count} notification${pillarBadge.count > 1 ? "s" : ""}, certains compteurs indisponibles`
                : pillarBadge?.count
                  ? `${p.title}, ${pillarBadge.count} notification${pillarBadge.count > 1 ? "s" : ""}`
                  : undefined;

            return (
              <Link
                key={p.id}
                href={p.href}
                onClick={onCloseMobile}
                aria-label={linkAria}
                className={`flex items-start gap-2.5 rounded-2xl px-3 py-2 text-sm font-semibold transition ${
                  active
                    ? "bg-[var(--dash-ink)] text-white shadow-sm"
                    : "text-[var(--dash-ink)] hover:bg-white/70"
                }`}
              >
                <span className="mt-0.5 shrink-0" aria-hidden>{PILLAR_ICONS[p.id] || "•"}</span>
                <span className="min-w-0 flex-1 leading-snug">{p.title}</span>
                {pillarBadge ? (
                  <NotificationCountBadge
                    count={pillarBadge.count}
                    unavailable={pillarBadge.unavailable}
                    partialUnavailable={pillarBadge.partialUnavailable}
                    compact={pillarBadge.compact}
                    decorative
                  />
                ) : active ? (
                  <span className="h-2 w-2 shrink-0 rounded-full bg-[var(--dash-lime)]" aria-hidden />
                ) : null}
              </Link>
            );
          })}

          {showMessagerie || showChannels ? (
            <Link
              href={showMessagerie ? "/messagerie" : "/channels"}
              onClick={onCloseMobile}
              className={`flex items-center gap-2.5 rounded-2xl px-3 py-2 text-sm font-semibold transition ${
                navActive("/messagerie")
                  ? "bg-[var(--dash-ink)] text-white shadow-sm"
                  : "text-[var(--dash-ink)] hover:bg-white/70"
              }`}
            >
              <span aria-hidden>💬</span>
              <span className="min-w-0 flex-1 truncate">Messagerie</span>
              {totalUnread > 0 ? (
                <NotificationCountBadge count={totalUnread} />
              ) : navActive("/messagerie") ? (
                <span className="h-2 w-2 shrink-0 rounded-full bg-[var(--dash-lime)]" aria-hidden />
              ) : null}
            </Link>
          ) : null}

          {(quickLinks.length > 0 || isOrgAdmin || showAnnuaireAppel) && (
            <div className="pt-3">
              <div className="mb-1.5 flex items-center justify-between gap-2 px-1">
                <p className="text-[10px] font-semibold uppercase tracking-[0.16em] text-[var(--dash-mid)]">
                  Raccourcis
                </p>
                {isOrgAdmin ? (
                  <Link
                    href="/parametres?tab=dashboard-links"
                    onClick={onCloseMobile}
                    className="rounded-full bg-[var(--dash-ink)] px-1.5 py-0.5 text-[9px] font-black text-white"
                    title="Gérer les raccourcis"
                  >
                    +
                  </Link>
                ) : null}
              </div>
              <div className="flex items-center gap-1">
              {quickLinks.length > 0 ? (
                <div
                  className="grid min-w-0 flex-1 gap-0"
                  style={{
                    gridTemplateColumns: `repeat(${quickLinks.length}, minmax(0, 1fr))`,
                  }}
                >
                  {quickLinks.map((link) => (
                    <a
                      key={link.id}
                      href={link.link}
                      target="_blank"
                      rel="noopener noreferrer"
                      onClick={onCloseMobile}
                      title={link.name}
                      aria-label={link.name}
                      className="flex h-14 w-full items-center justify-center rounded-xl transition hover:bg-white/60"
                    >
                      <QuickLinkIcon
                        src={link.img}
                        name={link.name}
                        className="relative h-10 w-10 overflow-hidden"
                      />
                    </a>
                  ))}
                </div>
              ) : isOrgAdmin ? (
                <Link
                  href="/parametres?tab=dashboard-links"
                  onClick={onCloseMobile}
                  className="rounded-2xl px-2 py-1.5 text-xs font-medium text-neutral-500 hover:bg-white/70"
                >
                  Ajouter…
                </Link>
              ) : null}
              {/* « Qui contacter ? » : annuaire vocal (personnel sauf professeurs). */}
              {showAnnuaireAppel ? (
                <div className="ml-auto border-l border-black/10 pl-1">
                  <AnnuaireAppel />
                </div>
              ) : null}
              </div>
            </div>
          )}
        </nav>

        <div className="space-y-2 px-2.5 pb-3 pt-1.5">
          <SidebarScoliaBlock onCloseMobile={onCloseMobile} />

          <div className="relative">
            <button
              type="button"
              onClick={() => setProfileOpen((v) => !v)}
              className="flex w-full items-center gap-3 rounded-2xl bg-white/80 px-3 py-2 text-left shadow-sm ring-1 ring-black/5 transition hover:bg-white"
            >
              {user?.imageUrl ? (
                <img
                  src={user.imageUrl}
                  alt=""
                  className="h-9 w-9 shrink-0 rounded-full object-cover"
                />
              ) : (
                <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-[var(--dash-lime)] text-sm font-black text-[var(--dash-ink)]">
                  {(user?.firstName?.[0] || user?.fullName?.[0] || "?").toUpperCase()}
                </div>
              )}
              <div className="min-w-0 flex-1 pr-6">
                <p className="truncate text-sm font-bold text-[var(--dash-ink)]">
                  {user?.fullName || user?.username || "Compte"}
                </p>
                <p className="truncate text-[11px] text-neutral-500">
                  {user?.primaryEmailAddress?.emailAddress || "Réglages"}
                </p>
              </div>
            </button>
            <div className="absolute right-2 top-1/2 z-10 -translate-y-1/2">
              <DashboardGlobalNotifications
                items={notifications}
                sourceStatus={sourceStatus}
                panelPlacement="top"
              />
            </div>

            {profileOpen ? (
              <div className="absolute bottom-[calc(100%+0.35rem)] left-0 right-0 z-20 overflow-hidden rounded-2xl border border-black/8 bg-white shadow-xl">
                <Link
                  href="/parametres"
                  onClick={() => {
                    setProfileOpen(false);
                    onCloseMobile();
                  }}
                  className="block px-4 py-3 text-sm font-semibold text-[var(--dash-ink)] hover:bg-[color:var(--dash-soft-muted)]"
                >
                  Paramètres
                </Link>
                <button
                  type="button"
                  onClick={() => {
                    setSecurityOpen(true);
                    setProfileOpen(false);
                  }}
                  className="block w-full px-4 py-3 text-left text-sm font-semibold text-[var(--dash-ink)] hover:bg-[color:var(--dash-soft-muted)]"
                >
                  Sécurité
                </button>
                <button
                  type="button"
                  onClick={() => {
                    signOutWithPortalReset("/");
                    setProfileOpen(false);
                  }}
                  className="block w-full border-t border-black/6 px-4 py-3 text-left text-sm font-semibold text-red-600 hover:bg-red-50"
                >
                  Se déconnecter
                </button>
              </div>
            ) : null}
          </div>
        </div>

        <AccountSecurityDialog open={securityOpen} onClose={() => setSecurityOpen(false)} />
      </aside>
    </>
  );
}
