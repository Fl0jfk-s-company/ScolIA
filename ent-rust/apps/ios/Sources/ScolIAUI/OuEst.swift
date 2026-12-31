#if os(iOS)
import Foundation
import ScolIACore
import SwiftUI

let ecranOuEst = EcranDeclare(.ouEst) { EcranOuEst(modele: $0.modele) }

// Socle 10, lot T4 : « où est cet élève », élèves sans cours, et « J'ai vu » d'un changement. Miroir de `OuEst.kt` (Android).

struct EcranOuEst: View {
    let modele: AppModele
    @State private var saisie = ""
    @State private var terme = ""
    @State private var usage = "recherche"
    @State private var reponse: String?
    @State private var erreur: String?

    var body: some View {
        List {
            Section {
                Text(OuEstEleve.journal).font(Academie.police(.footnote))
                Picker("Pour quoi", selection: $usage) {
                    ForEach(OuEstEleve.usages, id: \.0) { u in Text(u.1).tag(u.0) }
                }
                TextField("Nom de l'élève", text: $saisie).accessibilityIdentifier("ouest-recherche")
                Button("Chercher") { terme = saisie.trimmingCharacters(in: .whitespacesAndNewlines); reponse = nil }
                    .disabled(saisie.trimmingCharacters(in: .whitespacesAndNewlines).count < 2)
                if let r = reponse { Text(r).font(Academie.police(.headline)).accessibilityIdentifier("ouest-reponse") }
                if let e = erreur { MessageErreur(texte: e) }
            }
            if !terme.isEmpty {
                Chargeur(modele: modele, cle: "ouest-eleves-\(terme)", charger: {
                    Lecture(valeur: try await modele.client!.chercherEleves(terme), horsLigne: false, horodatage: Date())
                }) { liste, _ in
                    if liste.isEmpty { Text("Aucun élève trouvé.") }
                    ForEach(liste.prefix(20)) { e in
                        Button("\(e.prenom) \(e.nom)") { Task { await localiser(e) } }
                            .accessibilityIdentifier("ouest-eleve-\(e.id)")
                    }
                }
            }
            SansCoursSection(modele: modele)
        }
        .navigationTitle("Où est… ?")
        .masqueSiCapture()
    }

    @MainActor
    private func localiser(_ e: EleveCherche) async {
        erreur = nil
        do {
            let m = try await modele.client!.maintenantEleve(e.id, usage: usage)
            reponse = "\(e.prenom) \(e.nom) : \(OuEstEleve.phrase(m))"
            terme = ""
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
        }
    }
}

/// Le droit « demain » est plus étroit que « maintenant » (pas l'accueil) : un refus ne montre rien.
private struct SansCoursSection: View {
    let modele: AppModele

    var body: some View {
        Chargeur(modele: modele, cle: "sans-cours", charger: {
            var liste: [EleveSansCours]?
            do {
                liste = try await modele.client!.elevesSansCours(ColleCpge.aujourdhui())
            } catch ErreurApi.interdit(_), ErreurApi.codee(403, _) {
                liste = nil
            }
            return Lecture(valeur: liste, horsLigne: false, horodatage: Date())
        }) { (l: [EleveSansCours]?, _) in
            if let l {
                Section("Élèves sans cours aujourd'hui") {
                    if l.isEmpty { Text(OuEstEleve.aucunSansCours) }
                    ForEach(OuEstEleve.plages(l), id: \.titre) { p in
                        VStack(alignment: .leading) {
                            Text(p.titre).font(Academie.police(.headline))
                            ForEach(p.noms, id: \.self) { Text($0) }
                        }
                    }
                }
            }
        }
    }
}

/// « J'ai vu » : sans réponse une heure avant le cours, la vie scolaire est alertée.
struct ChangementsAConfirmer: View {
    let modele: AppModele
    let surMessage: (String) -> Void

    var body: some View {
        Chargeur(modele: modele, cle: "changements-a-confirmer", charger: {
            let l = try await modele.client!.changementsAConfirmer().filter { $0.vuLe == nil }
            return Lecture(valeur: l, horsLigne: false, horodatage: Date())
        }) { l, recharger in
            ForEach(l) { c in
                VStack(alignment: .leading, spacing: 6) {
                    Text(OuEstEleve.phraseChangement(c))
                    Button("J'ai vu") { Task { await vu(c.id, recharger) } }
                        .buttonStyle(.borderless)
                        .accessibilityIdentifier("chg-vu-\(c.id)")
                }
            }
        }
    }

    @MainActor
    private func vu(_ id: String, _ recharger: () -> Void) async {
        do {
            _ = try await modele.cles.executer("changement-vu:\(id)", famille: "changement-vu:") { (k: String) async throws -> Bool in
                try await modele.client!.confirmerChangement(id, cle: k)
                return true
            }
            surMessage("Merci, c'est noté.")
            recharger()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            surMessage(error.localizedDescription)
        }
    }
}
#endif
