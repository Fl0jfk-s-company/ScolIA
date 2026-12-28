#if os(iOS)
import ScolIACore
import SwiftUI

private func lue<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranSortieDemande = EcranDeclare(.sortieDemande) { EcranSortieDemande(modele: $0.modele) }

/// Famille : demander une sortie exceptionnelle et suivre la réponse (socle 14, AS3).
struct EcranSortieDemande: View {
    let modele: AppModele
    @State private var enfant: EnfantFamille?
    @State private var jour = ""
    @State private var creneau = "midi"
    @State private var motif = ""
    @State private var envoi = false
    @State private var erreur: String?
    @State private var version = 0

    var body: some View {
        Form {
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Section("Enfant") {
                Chargeur(modele: modele, cle: "sortie-enfants", charger: {
                    lue(try await modele.client!.mesEnfants().filter { $0.peutAutoriserSorties == true })
                }) { l, _ in
                    if l.isEmpty { Text("Aucun enfant pour qui vous pouvez autoriser une sortie.") }
                    ForEach(l) { e in
                        Button((enfant?.id == e.id ? "✓ " : "") + "\(e.prenom) \(e.nom)") { enfant = e }
                    }
                }
            }
            if let choisi = enfant {
                Section("Demande") {
                    TextField("Jour (AAAA-MM-JJ)", text: $jour)
                    Picker("Moment", selection: $creneau) {
                        ForEach(SortieDemande.creneaux, id: \.self) { Text(SortieDemande.libelleCreneau($0)).tag($0) }
                    }
                    TextField("Motif", text: $motif)
                    Button("Envoyer la demande") { Task { await envoyer(choisi) } }
                        .disabled(envoi || SortieDemande.corps(jour: jour, creneau: creneau, motif: motif) == nil)
                }
                Section("Mes demandes") {
                    Chargeur(modele: modele, cle: "sortie-demandes|\(choisi.id)|\(version)", charger: {
                        lue(try await modele.client!.demandesSortie(choisi.id))
                    }) { l, _ in
                        if l.isEmpty { Text("Aucune demande pour le moment.") }
                        ForEach(l) { d in
                            Ligne(titre: "\(d.jour) · \(SortieDemande.libelleCreneau(d.creneau)) · \(SortieDemande.libelleStatut(d.statut))", detail: d.motif)
                        }
                    }
                }
            }
        }
        .navigationTitle("Sortie exceptionnelle")
        .masqueSiCapture()
    }

    @MainActor
    private func envoyer(_ choisi: EnfantFamille) async {
        guard let corps = SortieDemande.corps(jour: jour, creneau: creneau, motif: motif) else { return }
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            _ = try await modele.cles.executer(SortieDemande.intention(choisi.id, corps)) { (k: String) in try await modele.client!.demanderSortie(choisi.id, corps, cle: k) }
            motif = ""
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
#endif
