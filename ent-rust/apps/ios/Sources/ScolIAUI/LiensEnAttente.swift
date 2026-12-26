#if os(iOS)
import ScolIACore
import SwiftUI

let ecranLiensEnAttente = EcranDeclare(.liensEnAttente) { EcranLiensEnAttente(modele: $0.modele) }

// Mes liens à confirmer (socle 2, famille), miroir de `LiensEnAttente.kt` (Android) : la personne que l'établissement a déclarée
// responsable d'un élève confirme ou refuse. Aucun accès n'est ouvert avant sa réponse ; le serveur juge que le lien est bien le sien.
// Une réponse passe par une confirmation (elle ouvre ou non l'accès au dossier d'un enfant). Rien en cache hors ligne.

struct EcranLiensEnAttente: View {
    let modele: AppModele
    @State private var choix: ChoixLien?
    @State private var envoi = false
    @State private var message: String?
    @State private var erreur: String?

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "liens-en-attente", charger: {
                Lecture(valeur: LiensEnAttente.trier(try await modele.client!.mesLiensEnAttente()), horsLigne: false, horodatage: Date())
            }) { liens, recharger in
                Section {
                    if let m = message { Text(m).font(Academie.police(.headline)) }
                    Text(LiensEnAttente.intro).font(Academie.police(.footnote))
                    if liens.isEmpty { Text(LiensEnAttente.aucun) }
                    if let e = erreur, choix == nil { MessageErreur(texte: e) }
                    ForEach(liens) { l in
                        VStack(alignment: .leading, spacing: 6) {
                            Text(LiensEnAttente.libelle(l)).font(Academie.police(.headline))
                            Button("Confirmer") { erreur = nil; choix = ChoixLien(lien: l, accepter: true) }
                                .buttonStyle(.borderless).disabled(envoi)
                                .accessibilityLabel(LiensEnAttente.libelleBouton("Confirmer", l))
                                .accessibilityIdentifier("lien-confirmer-\(l.id)")
                            Button("Ce n'est pas moi / Refuser", role: .destructive) { erreur = nil; choix = ChoixLien(lien: l, accepter: false) }
                                .buttonStyle(.borderless).disabled(envoi)
                                .accessibilityLabel(LiensEnAttente.libelleBouton("Ce n'est pas moi / Refuser", l))
                                .accessibilityIdentifier("lien-refuser-\(l.id)")
                        }
                    }
                }
                .confirmationDialog(
                    choix.map { $0.accepter ? "Confirmer ce lien ?" : "Refuser ce lien ?" } ?? "",
                    isPresented: Binding(get: { choix != nil }, set: { if !$0 { choix = nil } }),
                    titleVisibility: .visible
                ) {
                    if let c = choix {
                        Button(c.accepter ? "Confirmer" : "Refuser", role: c.accepter ? nil : .destructive) { Task { await repondre(c, recharger) } }
                    }
                } message: {
                    if let c = choix {
                        Text(LiensEnAttente.libelle(c.lien) + "\n" + (c.accepter
                            ? "Vous aurez accès aux informations de cet élève."
                            : "Aucun accès ne sera ouvert et l'établissement en sera informé."))
                    }
                }
            }
        }
        .navigationTitle("Mes liens à confirmer")
        .masqueSiCapture()
    }

    @MainActor
    private func repondre(_ c: ChoixLien, _ recharger: () -> Void) async {
        envoi = true
        erreur = nil
        defer { envoi = false; choix = nil }
        do {
            try await modele.cles.executer(LiensEnAttente.intention(c.lien.id, accepter: c.accepter), famille: LiensEnAttente.familleIntention) { (k: String) async throws -> Void in
                try await modele.client!.repondreLienEnAttente(c.lien.id, accepter: c.accepter, cle: k)
            }
            message = LiensEnAttente.messageIssue(c.accepter)
            recharger()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.interdit {
            erreur = LiensEnAttente.refus
        } catch {
            erreur = error.localizedDescription
        }
    }
}

private struct ChoixLien: Identifiable {
    let lien: LienEnAttente
    let accepter: Bool
    var id: String { lien.id + (accepter ? "/oui" : "/non") }
}
#endif
