#if os(iOS)
import ScolIACore
import SwiftUI

let ecranRepartitionsPaiement = EcranDeclare(.repartitionsPaiement) { EcranRepartitionsPaiement(modele: $0.modele) }

// « Répartition de paiement » (socle 24, famille), miroir de `RepartitionsPaiement.kt` (Android) : accepter ou refuser un changement
// de payeur qui attend la réponse du payeur désigné. Le serveur cloisonne et juge tout. Rien en cache hors ligne.

private struct Reponse: Identifiable {
    let d: DesignationAAccepter
    let accepte: Bool
    var id: String { d.groupeId + (accepte ? "-oui" : "-non") }
}

struct EcranRepartitionsPaiement: View {
    let modele: AppModele
    @State private var reponse: Reponse?
    @State private var envoi = false
    @State private var message: String?
    @State private var erreur: String?

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "repartitions-paiement", charger: {
                let l: [DesignationAAccepter]
                do { l = RepartitionsPaiement.trier(try await modele.client!.designationsAAccepter()) } catch ErreurApi.interdit { l = [] }
                return Lecture(valeur: l, horsLigne: false, horodatage: Date())
            }) { liste, recharger in
                Group {
                    Section {
                        if let e = erreur { MessageErreur(texte: e) }
                        if let m = message { Text(m) }
                        if liste.isEmpty { Text(RepartitionsPaiement.aucune) }
                    }
                    ForEach(liste) { d in
                        Section(RepartitionsPaiement.titre(d)) {
                            ForEach(Array(d.mesParts.enumerated()), id: \.offset) { _, p in
                                Text("Votre part : \(RepartitionsPaiement.pourcentage(p.partBps)) (\(p.libelle))")
                            }
                            Text(RepartitionsPaiement.phraseAutresPayeurs(d.autresPayeurs)).font(.footnote)
                            Button("Accepter") { reponse = Reponse(d: d, accepte: true) }.disabled(envoi)
                            Button("Refuser", role: .destructive) { reponse = Reponse(d: d, accepte: false) }.disabled(envoi)
                        }
                    }
                    Section { Text(RepartitionsPaiement.mentionWeb).font(.footnote).foregroundStyle(.secondary) }
                }
                .confirmationDialog(reponse?.accepte == false ? "Refuser la répartition ?" : "Accepter la répartition ?",
                                    isPresented: Binding(get: { reponse != nil }, set: { if !$0 { reponse = nil } }), titleVisibility: .visible) {
                    if let r = reponse {
                        Button(r.accepte ? "Accepter" : "Refuser", role: r.accepte ? nil : .destructive) { Task { await repondre(r, recharger) } }
                    }
                } message: {
                    Text(reponse?.accepte == false ? RepartitionsPaiement.confirmerRefuser : RepartitionsPaiement.confirmerAccepter)
                }
            }
        }
        .navigationTitle("Répartition de paiement")
        .masqueSiCapture()
    }

    @MainActor
    private func repondre(_ r: Reponse, _ recharger: () -> Void) async {
        envoi = true
        erreur = nil
        message = nil
        defer { envoi = false; reponse = nil }
        let groupe = r.d.groupeId
        do {
            let res: ResultatDesignation
            if r.accepte {
                res = try await modele.cles.executer(RepartitionsPaiement.intention("accepter", groupe)) { (k: String) async throws -> ResultatDesignation in
                    try await modele.client!.accepterDesignation(groupe, cle: k)
                }
            } else {
                res = try await modele.cles.executer(RepartitionsPaiement.intention("refuser", groupe)) { (k: String) async throws -> ResultatDesignation in
                    try await modele.client!.refuserDesignation(groupe, cle: k)
                }
            }
            message = RepartitionsPaiement.phraseReponse(accepte: r.accepte, statut: res.statut)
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
