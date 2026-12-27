#if os(iOS)
import ScolIACore
import SwiftUI

let ecranRemplacements = EcranDeclare(.remplacements) { EcranRemplacements(modele: $0.modele, moi: $0.me.userId) }

/// Répondre aux demandes de remplacement de surveillants, miroir de `RemplacementsSurveillants.kt`.
struct EcranRemplacements: View {
    let modele: AppModele
    let moi: String
    @State private var version = 0
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        List {
            if let erreur { Text(erreur).foregroundStyle(.red).accessibilityIdentifier("remplacements-erreur") }
            Chargeur(modele: modele, cle: "remplacements-\(version)", charger: {
                Lecture(valeur: try await modele.client!.remplacementsSurveillants(), horsLigne: false, horodatage: Date())
            }) { l, _ in
                let demandes = RemplacementsSurveillants.miennes(l)
                if demandes.isEmpty {
                    Text("Aucune demande de remplacement pour vous.").accessibilityIdentifier("remplacements-vide")
                }
                ForEach(demandes) { d in
                    Section(RemplacementsSurveillants.titre(d)) {
                        Ligne(titre: RemplacementsSurveillants.detail(d), detail: "", droite: RemplacementsSurveillants.etat(d))
                        ForEach(d.creneaux) { c in creneau(d, c) }
                    }
                }
            }
        }
        .navigationTitle("Remplacements")
    }

    @ViewBuilder
    private func creneau(_ d: DemandeRemplacement, _ c: CreneauRemplacement) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(RemplacementsSurveillants.horaire(c)).font(Academie.police(.headline))
            if let retenu = c.retenu { Text("Retenu : \(retenu)").font(Academie.police(.footnote)) }
            if d.etat == "ouverte" {
                let r = RemplacementsSurveillants.maReponse(c, moi: moi)
                Text(RemplacementsSurveillants.libelleReponse(r)).font(Academie.police(.footnote))
                HStack {
                    Button("Disponible") { repondre(d.id, c.id, true) }
                        .disabled(envoi || r == true)
                        .accessibilityIdentifier("remplacement-oui-\(c.id)")
                    Button("Pas disponible") { repondre(d.id, c.id, false) }
                        .disabled(envoi || r == false)
                        .accessibilityIdentifier("remplacement-non-\(c.id)")
                }
                // Sans style explicite, une ligne de liste déclenche tous ses boutons à la fois.
                .buttonStyle(.bordered)
            }
        }
    }

    private func repondre(_ demande: String, _ creneau: String, _ disponible: Bool) {
        envoi = true
        erreur = nil
        Task {
            do {
                _ = try await modele.client!.repondreRemplacement(demande: demande, creneau: creneau, disponible: disponible)
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch {
                erreur = error.localizedDescription
            }
            envoi = false
            version += 1
        }
    }
}
#endif
