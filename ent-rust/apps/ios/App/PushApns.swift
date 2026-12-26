import ScolIACore
import ScolIAUI
import SwiftUI
import UIKit
import UserNotifications

/// Jeton APNs de l'appareil. Reçu par le délégué de l'appli (`didRegisterForRemoteNotificationsWithDeviceToken`), rendu
/// au `ServiceConnexion` qui l'inscrit auprès du serveur (`POST /devices/push`). Le texte affiché reste neutre (serveur).
@MainActor
final class RelaisApns {
    static let partage = RelaisApns()

    private var dernierJeton: String?
    private var attentes: [CheckedContinuation<String?, Never>] = []
    private weak var modele: AppModele?
    private var cibleEnAttente: String?

    /// Lien avec le modèle de l'appli ; une notification touchée avant ce lien (démarrage à froid) est rejouée.
    func brancher(_ m: AppModele) {
        modele = m
        if let c = cibleEnAttente { cibleEnAttente = nil; m.ouvrirDepuisPush(c) }
    }

    func ouvrir(cible: String) {
        if let m = modele { m.ouvrirDepuisPush(cible) } else { cibleEnAttente = cible }
    }

    func jetonRecu(_ hex: String) {
        let nouveau = hex != dernierJeton
        dernierJeton = hex
        let enAttente = attentes
        attentes.removeAll()
        if enAttente.isEmpty {
            // Jeton renouvelé par Apple hors d'une demande : on le remet au serveur. Le même jeton est déjà inscrit : le redemander
            // ici relancerait `registerForRemoteNotifications`, donc cet appel, sans fin.
            if nouveau { modele?.actualiserPush() }
        } else {
            for a in enAttente { a.resume(returning: hex) }
        }
    }

    func echec() {
        let enAttente = attentes
        attentes.removeAll()
        for a in enAttente { a.resume(returning: nil) }
    }

    /// Demande l'autorisation (une seule fois : la suite est silencieuse), puis le jeton. `nil` si refus ou pas de jeton en 15 s.
    func jeton() async -> String? {
        let accorde = (try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge])) ?? false
        guard accorde else { return nil }
        UIApplication.shared.registerForRemoteNotifications()
        if let j = dernierJeton { return j }
        return await withCheckedContinuation { suite in
            attentes.append(suite)
            Task { [weak self] in
                try? await Task.sleep(nanoseconds: 15_000_000_000)
                self?.echec()
            }
        }
    }
}

struct FournisseurPushApns: FournisseurPush {
    let plateforme = "ios"
    func jetonAppareil() async -> String? { await RelaisApns.partage.jeton() }
}

final class DelegateScolIA: NSObject, UIApplicationDelegate, UNUserNotificationCenterDelegate {
    func application(_ application: UIApplication, didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]? = nil) -> Bool {
        UNUserNotificationCenter.current().delegate = self
        return true
    }

    func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data) {
        let hex = OuverturePush.jetonHex(deviceToken)
        Task { @MainActor in RelaisApns.partage.jetonRecu(hex) }
    }

    func application(_ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error) {
        Task { @MainActor in RelaisApns.partage.echec() }
    }

    /// Appli au premier plan : bandeau neutre quand même (le texte vient du serveur, sans contenu).
    func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification) async -> UNNotificationPresentationOptions {
        [.banner, .sound]
    }

    /// Toucher : l'appli s'ouvre sur l'écran visé (`cible`), jamais sur un contenu du message.
    func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse) async {
        let cible = OuverturePush.cible(userInfo: response.notification.request.content.userInfo) ?? "notifications"
        await MainActor.run { RelaisApns.partage.ouvrir(cible: cible) }
    }
}
