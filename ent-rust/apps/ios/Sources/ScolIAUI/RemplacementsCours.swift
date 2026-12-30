#if os(iOS)
import Foundation
import ScolIACore
import SwiftUI

let ecranRemplacementsCours = EcranDeclare(.remplacementsCours) { EcranRemplacementsCours(modele: $0.modele) }

// Répondre à une demande de remplacement ou confirmer une désignation, en un geste. Miroir de `RemplacementsCours.kt` (Android).

struct EcranRemplacementsCours: View {
    let modele: AppModele
    @State private var message: String?
    @State private var erreur: String?
    @State private var envoi = false

    var body: some View {
        List {
            if let m = message { Section { Text(m).font(Academie.police(.headline)) } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            ChangementsAConfirmer(modele: modele) { message = $0 }
            Chargeur(modele: modele, cle: "remplacements-cours", charger: {
                let l = try await modele.client!.mesRemplacementsCours()
                return Lecture(valeur: RemplacementsCours.trier(l), horsLigne: false, horodatage: Date())
            }) { l, recharger in
                if l.isEmpty { Text(RemplacementsCours.aucun) }
                ForEach(l) { s in
                    VStack(alignment: .leading, spacing: 6) {
                        Text(RemplacementsCours.titre(s)).font(Academie.police(.headline))
                        Text(RemplacementsCours.detail(s)).font(Academie.police(.subheadline))
                        Text(RemplacementsCours.libelleEtat(s))
                        if RemplacementsCours.aRepondre(s) {
                            Button("J'accepte") { Task { await agir("accepter", s.id, RemplacementsCours.accepte, recharger) } }
                                .buttonStyle(.borderless).disabled(envoi)
                                .accessibilityIdentifier("remp-oui-\(s.id)")
                            Button("Je ne peux pas", role: .destructive) { Task { await agir("refuser", s.id, RemplacementsCours.refuse, recharger) } }
                                .buttonStyle(.borderless).disabled(envoi)
                                .accessibilityIdentifier("remp-non-\(s.id)")
                        }
                        if RemplacementsCours.aConfirmer(s) {
                            Button("Bien reçu") { Task { await agir("accuser", s.id, RemplacementsCours.accuse, recharger) } }
                                .buttonStyle(.borderless).disabled(envoi)
                                .accessibilityIdentifier("remp-recu-\(s.id)")
                        }
                    }
                }
            }
        }
        .navigationTitle("Mes remplacements de cours")
        .masqueSiCapture()
    }

    @MainActor
    private func agir(_ action: String, _ id: String, _ succes: String, _ recharger: () -> Void) async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            _ = try await modele.cles.executer(RemplacementsCours.intention(action, id), famille: RemplacementsCours.familleIntention) { (k: String) async throws -> SollicitationCours in
                switch action {
                case "accepter": return try await modele.client!.accepterRemplacement(id, cle: k)
                case "refuser": return try await modele.client!.refuserRemplacement(id, cle: k)
                default: return try await modele.client!.accuserRemplacement(id, cle: k)
                }
            }
            message = succes
            recharger()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.codee(409, _), ErreurApi.refus(409, _) {
            message = RemplacementsCours.plusOuverte
            recharger()
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
