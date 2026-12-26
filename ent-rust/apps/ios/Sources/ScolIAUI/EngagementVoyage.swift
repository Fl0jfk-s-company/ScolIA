#if os(iOS)
import ScolIACore
import SwiftUI

let ecranEngagementVoyage = EcranDeclare(.engagementVoyage) { EcranEngagementVoyage(modele: $0.modele) }

// « Autorisation de voyage » (famille), miroir de `EngagementVoyage.kt` (Android) : accepter ou refuser, pour son enfant, l'engagement
// d'une sortie ou d'un voyage. Le serveur juge tout. Rien en cache hors ligne ; paiements et pièces restent sur le web.

private struct Choix: Identifiable {
    let e: EngagementVoyage
    let decision: String
    var id: String { e.id + decision }
}

struct EcranEngagementVoyage: View {
    let modele: AppModele
    @State private var choix: Choix?
    @State private var envoi = false
    @State private var message: String?
    @State private var erreur: String?

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "engagement-voyage", charger: {
                let l: [EngagementVoyage]
                do { l = EngagementVoyageEcran.trier(try await modele.client!.engagementsVoyage()) } catch ErreurApi.interdit { l = [] }
                return Lecture(valeur: l, horsLigne: false, horodatage: Date())
            }) { liste, recharger in
                Section {
                    if let e = erreur { MessageErreur(texte: e) }
                    if let m = message { Text(m) }
                    if liste.isEmpty { Text(EngagementVoyageEcran.aucun) }
                }
                .confirmationDialog(choix?.decision == "refuse" ? "Refuser la participation ?" : "Autoriser la participation ?",
                                    isPresented: Binding(get: { choix != nil }, set: { if !$0 { choix = nil } }), titleVisibility: .visible) {
                    if let c = choix {
                        Button(c.decision == "accepte" ? "Autoriser" : "Refuser", role: c.decision == "accepte" ? nil : .destructive) { Task { await signer(c, recharger) } }
                    }
                } message: {
                    if let c = choix { Text("\(EngagementVoyageEcran.titre(c.e)), \(EngagementVoyageEcran.periode(c.e)).") }
                }
                ForEach(liste) { e in
                    Section(EngagementVoyageEcran.titre(e)) {
                        Text(EngagementVoyageEcran.periode(e))
                        if let p = e.pointRendezVous, !p.isEmpty { Text("Rendez-vous : \(p)").font(Academie.police(.callout)) }
                        Text(EngagementVoyageEcran.libelleDecision(e.decision)).font(Academie.police(.callout))
                        if e.signable {
                            Button("J'autorise") { choix = Choix(e: e, decision: "accepte") }.disabled(envoi)
                            Button("Je refuse", role: .destructive) { choix = Choix(e: e, decision: "refuse") }.disabled(envoi)
                        }
                    }
                }
                Section { Text(EngagementVoyageEcran.mentionWeb).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
            }
        }
        .navigationTitle("Autorisation de voyage")
        .masqueSiCapture()
    }

    @MainActor
    private func signer(_ c: Choix, _ recharger: () -> Void) async {
        envoi = true
        erreur = nil
        message = nil
        defer { envoi = false; choix = nil }
        do {
            _ = try await modele.cles.executer(EngagementVoyageEcran.intention(c.e, c.decision), famille: EngagementVoyageEcran.famille(c.e)) { (k: String) async throws -> EtatEngagementVoyage in
                try await modele.client!.signerEngagementVoyage(c.e, decision: c.decision, cle: k)
            }
            message = EngagementVoyageEcran.phrase(c.decision)
            recharger()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
