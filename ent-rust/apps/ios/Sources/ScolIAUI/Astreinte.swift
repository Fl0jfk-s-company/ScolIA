#if os(iOS)
import ScolIACore
import SwiftUI

/// Astreinte (socle 44), miroir de `Astreinte.kt` : mes alertes en attente et l'accusé de réception.
struct EcranAstreinte: View {
    let modele: AppModele
    @State private var version = 0
    @State private var envoi = false
    @State private var erreur: String?

    private func accuser(_ intervention: String) {
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            do {
                try await modele.client!.accuserAstreinte(intervention)
                version += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch {
                erreur = error.localizedDescription
            }
        }
    }

    var body: some View {
        List {
            if let e = erreur { MessageErreur(texte: e) }
            Chargeur(modele: modele, cle: "appels-astreinte#\(version)", charger: {
                let l = try await modele.client!.appelsAstreinte()
                return Lecture(valeur: l.filter { $0.pourMoi && $0.accuseLe == nil }, horsLigne: false, horodatage: Date())
            }) { liste, _ in
                if liste.isEmpty { Text("Aucune alerte en attente.") }
                ForEach(liste) { a in
                    Ligne(titre: a.lieu ?? "Lieu non précisé", detail: "En attente de votre accusé")
                    Button("J'accuse réception") { accuser(a.interventionId) }
                        .disabled(envoi)
                }
            }
        }
        .navigationTitle("Astreinte")
    }
}
#endif
