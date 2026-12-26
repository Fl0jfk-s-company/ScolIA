#if os(iOS)
import ScolIACore
import SwiftUI

/// Choix alimentaires (R7) et remises (R6) d'un élève, miroir de `RepasPlus.kt`. Rien n'est montré à un élève mineur : le
/// serveur refuse, et la famille déclare. La remise porte sur la semaine affichée.
struct PreferencesEtRemises: View {
    let modele: AppModele
    let eleveId: String
    let lundi: Date
    @State private var ouvert = false
    @State private var version = 0
    @State private var message: String?
    @State private var envoi = false

    private struct Donnees {
        let preferences: PreferencesRepas?
        let remises: [RemiseRepas]?
    }

    var body: some View {
        Button("Choix alimentaires et remises") { ouvert.toggle() }
            .accessibilityIdentifier("choix-remises-\(eleveId)")
        if ouvert {
            if let m = message { Text(m) }
            Chargeur(modele: modele, cle: "choix-\(eleveId)#\(version)", charger: {
                var preferences: PreferencesRepas?
                var remises: [RemiseRepas]?
                do { preferences = try await modele.client!.preferencesRepas(eleveId) } catch ErreurApi.interdit {}
                do { remises = try await modele.client!.remisesRepas(eleveId) } catch ErreurApi.interdit {}
                return Lecture(valeur: Donnees(preferences: preferences, remises: remises), horsLigne: false, horodatage: Date())
            }) { (d: Donnees, _) in
                if let p = d.preferences, p.actives || !p.codes.isEmpty {
                    Text("Choix alimentaires, vus de la seule restauration. Une allergie se signale à l'infirmerie.").font(.footnote)
                    ForEach(RestaurationPlus.preferences, id: \.self) { code in
                        Button {
                            envoyer("Choix enregistrés.") {
                                try await modele.client!.poserPreferencesRepas(eleveId, RestaurationPlus.basculer(p.codes, code))
                            }
                        } label: {
                            HStack {
                                Text(RestaurationPlus.libelle(code))
                                Spacer()
                                if p.codes.contains(code) { Image(systemName: "checkmark") }
                            }
                        }
                        .disabled(envoi)
                        .accessibilityIdentifier("preference-\(code)")
                    }
                }
                if let remises = d.remises {
                    Text("Remise pour la semaine du \(Restauration.libelleJour(lundi))").font(.headline)
                    ForEach(remises) { r in
                        Ligne(titre: "Du \(r.du) au \(r.au)", detail: RestaurationPlus.libelle(r.motif), droite: RestaurationPlus.libelle(r.statut))
                    }
                    ForEach(RestaurationPlus.motifsRemise, id: \.self) { motif in
                        Button("Demander : \(RestaurationPlus.libelle(motif))") {
                            let corps = DemandeRemiseBody(du: Restauration.iso(lundi), au: Restauration.iso(Restauration.ajouterJours(lundi, 4)), motif: motif)
                            envoyer("Demande envoyée.") { try await modele.client!.demanderRemiseRepas(eleveId, corps) }
                        }
                        .disabled(envoi)
                        .accessibilityIdentifier("remise-\(motif)")
                    }
                }
            }
        }
    }

    private func envoyer(_ succes: String, _ action: @escaping () async throws -> Void) {
        envoi = true
        Task { @MainActor in
            do {
                try await action()
                message = succes
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                message = "L'opération n'a pas abouti. Réessayez."
            }
            envoi = false
            version += 1
        }
    }
}
#endif
