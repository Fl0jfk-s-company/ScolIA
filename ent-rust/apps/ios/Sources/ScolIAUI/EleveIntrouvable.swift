#if os(iOS)
import ScolIACore
import SwiftUI

private func fraiche<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranEleveIntrouvable = EcranDeclare(.eleveIntrouvable) { EcranEleveIntrouvable(modele: $0.modele) }

/// Procédure « élève introuvable » (socle 14) : ouvrir depuis un appel ou le portail, suivre les étapes, clore.
struct EcranEleveIntrouvable: View {
    let modele: AppModele
    @State private var ouverte: String?
    @State private var version = 0
    @State private var saisie = ""
    @State private var terme = ""
    @State private var origine = "appel"
    @State private var note = ""
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        List {
            if let e = erreur { Section { MessageErreur(texte: e) } }
            if let id = ouverte { fiche(id) } else { accueil }
        }
        .navigationTitle("Élève introuvable")
        .masqueSiCapture()
    }

    @ViewBuilder private var accueil: some View {
        Section("Signaler") {
            Picker("Signalé depuis", selection: $origine) {
                ForEach(EleveIntrouvable.origines, id: \.0) { Text($0.1).tag($0.0) }
            }
            TextField("Nom ou prénom", text: $saisie).autocorrectionDisabled()
            Button("Chercher l'élève") {
                if FicheEleve.termeRecevable(saisie) { terme = saisie.trimmingCharacters(in: .whitespaces) }
            }
            if !terme.isEmpty {
                Chargeur(modele: modele, cle: "introuvable-eleves|\(terme)", charger: {
                    do { return fraiche(try await modele.client!.listerEleves(terme, decalage: 0)) }
                    catch ErreurApi.interdit { return fraiche(EleveListe()) }
                }) { l, _ in
                    ForEach(l.eleves) { e in
                        Button("Ouvrir la recherche : \(FicheEleve.nomComplet(e))") {
                            let corps = RechercheOuverture(eleveId: e.id, origine: origine)
                            agir("recherche:\(e.id):\(origine)") { k in try await modele.client!.ouvrirRecherche(corps, cle: k) }
                        }
                    }
                }
            }
        }
        Section("Recherches") {
            Chargeur(modele: modele, cle: "introuvable-liste|\(version)", charger: {
                fraiche(try await modele.client!.recherchesEleves())
            }) { l, _ in
                if l.isEmpty { Text("Aucune recherche.") }
                ForEach(l) { r in
                    Button("\(r.eleveLabel) · \(r.issue.map { EleveIntrouvable.libelle(EleveIntrouvable.issues, $0) } ?? "En cours")") { ouverte = r.id }
                }
            }
        }
    }

    @ViewBuilder private func fiche(_ id: String) -> some View {
        Button("Retour") { ouverte = nil }
        Chargeur(modele: modele, cle: "introuvable-\(id)|\(version)", charger: {
            fraiche(try await modele.client!.rechercheEleve(id))
        }) { d, _ in
            Text(d.recherche.eleveLabel).font(.headline)
            Text("Dernières traces du jour").font(.subheadline)
            if d.lieux.isEmpty { Text("Aucune trace enregistrée aujourd'hui.") }
            ForEach(d.lieux, id: \.self) { Ligne(titre: $0.libelle, detail: $0.heure) }
            Text("Personnes à appeler").font(.subheadline)
            ForEach(d.contacts, id: \.self) { c in
                Ligne(titre: "\(c.nom) (\(c.relation))", detail: [c.telephone, c.telephone2].compactMap { $0 }.joined(separator: " · "))
            }
            Text("Liste de contrôle").font(.subheadline)
            ForEach(d.controle, id: \.self) { c in
                Ligne(titre: EleveIntrouvable.libelle(EleveIntrouvable.etapes, c.code), detail: c.faite ? "Fait" : "À faire")
            }
            ForEach(d.etapes, id: \.self) { e in Text("\(EleveIntrouvable.libelle(EleveIntrouvable.etapes, e.code)) \(e.note)") }
            if d.recherche.clotureLe == nil {
                TextField("Note, ou compte rendu pour clore", text: $note)
                Menu("Noter une étape") {
                    ForEach(EleveIntrouvable.etapes, id: \.0) { code, libelle in
                        Button(libelle) {
                            let corps = EtapeSaisie(code: code, note: note.trimmingCharacters(in: .whitespacesAndNewlines))
                            agir("etape:\(id):\(code):\(note):\(version)") { k in try await modele.client!.noterEtapeRecherche(id, corps, cle: k) }
                        }
                    }
                }.disabled(envoi)
                Menu("Clore (compte rendu obligatoire)") {
                    ForEach(EleveIntrouvable.issues, id: \.0) { code, libelle in
                        Button(libelle) {
                            let corps = ClotureRecherche(issue: code, compteRendu: note.trimmingCharacters(in: .whitespacesAndNewlines))
                            agir("cloture:\(id):\(code)") { k in try await modele.client!.cloreRecherche(id, corps, cle: k) }
                        }
                    }
                }.disabled(envoi || note.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            } else {
                Text(d.recherche.compteRendu ?? "")
            }
        }
    }

    private func agir(_ intention: String, _ action: @escaping (String) async throws -> RechercheDetail) {
        guard !envoi else { return }
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            do {
                let d = try await modele.cles.executer(intention) { (k: String) in try await action(k) }
                ouverte = d.recherche.id
                note = ""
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
}
#endif
