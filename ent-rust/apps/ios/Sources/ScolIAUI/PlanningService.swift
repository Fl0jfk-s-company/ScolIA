#if os(iOS)
import ScolIACore
import SwiftUI

let ecranPlanningService = EcranDeclare(.planningService) { EcranPlanningService(modele: $0.modele) }

/// Ses services de la semaine et de la suivante, et les échanges à accepter ou refuser, miroir de `PlanningService.kt`.
struct EcranPlanningService: View {
    let modele: AppModele
    @State private var version = 0
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        List {
            if let erreur { Text(erreur).foregroundStyle(.red).accessibilityIdentifier("planning-erreur") }
            Section("Services") {
                Chargeur(modele: modele, cle: "planning-\(version)", charger: {
                    let p = PlanningService.periode()
                    return Lecture(valeur: try await modele.client!.monPlanningService(du: p.du, au: p.au), horsLigne: false,
                                   horodatage: Date())
                }) { l, _ in
                    if l.isEmpty { Text("Aucun service prévu ces deux semaines.").accessibilityIdentifier("planning-vide") }
                    ForEach(Array(l.enumerated()), id: \.offset) { _, s in
                        Ligne(titre: PlanningService.titre(s), detail: PlanningService.horaire(s), droite: s.absent ? "Absent" : "")
                    }
                }
            }
            Section("Échanges") {
                Chargeur(modele: modele, cle: "echanges-\(version)", charger: {
                    // Un compte sans fiche d'agent n'a pas d'échanges : ce refus n'est pas une panne à montrer.
                    var l: [EchangeService] = []
                    do {
                        l = try await modele.client!.echangesService()
                    } catch ErreurApi.interdit {
                    } catch ErreurApi.codee(403, _) {
                    }
                    return Lecture(valeur: l, horsLigne: false, horodatage: Date())
                }) { l, _ in
                    let miens = PlanningService.miens(l)
                    if miens.isEmpty { Text("Aucun échange.") }
                    ForEach(miens) { e in echange(e) }
                }
            }
        }
        .navigationTitle("Mon planning de service")
    }

    private func echange(_ e: EchangeService) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(PlanningService.texte(e))
            Text(PlanningService.etat(e)).font(Academie.police(.footnote))
            if PlanningService.aRepondre(e) {
                HStack {
                    Button("Accepter") { repondre(e.id, true) }
                        .disabled(envoi)
                        .accessibilityIdentifier("echange-oui-\(e.id)")
                    Button("Refuser") { repondre(e.id, false) }
                        .disabled(envoi)
                        .accessibilityIdentifier("echange-non-\(e.id)")
                }
                // Sans style explicite, une ligne de liste déclenche tous ses boutons à la fois.
                .buttonStyle(.bordered)
            }
        }
    }

    private func repondre(_ id: String, _ accepter: Bool) {
        envoi = true
        erreur = nil
        Task {
            do {
                try await modele.client!.repondreEchangeService(id: id, accepter: accepter)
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
