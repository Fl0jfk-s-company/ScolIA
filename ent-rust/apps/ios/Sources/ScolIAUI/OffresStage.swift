#if os(iOS)
import SwiftUI
import ScolIACore

private struct PageOffres {
    let offres: [OffreStage]
    let candidatures: [CandidatureStage]
    let eleves: [EleveSuivi]
}

/// Offres de stage ouvertes et candidatures de l'élève, miroir de `OffresStage.kt`.
struct OffresStageVue: View {
    let modele: AppModele
    @State private var version = 0
    @State private var erreur: String?

    var body: some View {
        Chargeur(modele: modele, cle: "offres-stage-\(version)", charger: {
            let c = modele.client!
            let page = PageOffres(offres: try await c.offresStage(), candidatures: try await c.candidaturesStage(),
                                  eleves: try await c.elevesSuivisStage())
            return Lecture(valeur: page, horsLigne: false, horodatage: Date())
        }) { page, _ in
            List {
                let ouvertes = OffresStage.ouvertes(page.offres)
                if ouvertes.isEmpty { Text("Aucune offre ouverte.") }
                ForEach(ouvertes) { o in
                    Section {
                        Ligne(titre: o.intitule, detail: OffresStage.detail(o))
                        if let d = o.description { Text(d) }
                        if let d = o.conditions { Text(d) }
                        if !page.eleves.isEmpty {
                            NavigationLink("Candidater") {
                                Candidater(modele: modele, offre: o, eleves: page.eleves) { version += 1 }
                            }
                        }
                    }
                }
                if !page.candidatures.isEmpty {
                    Section("Mes candidatures") {
                        ForEach(page.candidatures) { c in
                            Ligne(titre: c.intitule, detail: "\(c.eleve) · \(c.organisme) · \(OffresStage.etatCandidature(c.etat))")
                            if OffresStage.retirable(c.etat) {
                                Button("Retirer") { Task { await retirer(c.id) } }
                            }
                        }
                    }
                }
                if let e = erreur { MessageErreur(texte: e) }
            }
        }
        .navigationTitle("Offres de stage")
    }

    @MainActor
    private func retirer(_ id: String) async {
        erreur = nil
        do {
            try await modele.client!.retirerCandidatureStage(id)
            version += 1
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            erreur = error.localizedDescription
        }
    }
}

private struct Candidater: View {
    let modele: AppModele
    let offre: OffreStage
    let eleves: [EleveSuivi]
    let fait: () -> Void
    @Environment(\.dismiss) private var fermer
    @State private var eleve = ""
    @State private var message = ""
    @State private var erreur: String?
    @State private var enCours = false
    /// La même clé pour les nouvelles tentatives de ce formulaire.
    @State private var cle = UUID().uuidString

    var body: some View {
        Form {
            Text(offre.intitule)
            if eleves.count > 1 {
                Picker("Pour", selection: $eleve) { ForEach(eleves) { Text($0.eleve).tag($0.eleveId) } }
            }
            TextField("Quelques mots de motivation", text: $message, axis: .vertical)
            Button("Envoyer ma candidature") { Task { await envoyer() } }.disabled(enCours)
            if let e = erreur { MessageErreur(texte: e) }
        }
        .navigationTitle("Candidater")
        .onAppear { if eleve.isEmpty { eleve = eleves.first?.eleveId ?? "" } }
    }

    @MainActor
    private func envoyer() async {
        enCours = true
        erreur = nil
        do {
            try await modele.client!.candidaterOffreStage(offre.id, eleveId: eleve, message: message, cle: cle)
            fait()
            fermer()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            erreur = error.localizedDescription
        }
        enCours = false
    }
}

/// Demandes d'avenant d'un stage, et la demande d'un changement.
struct AvenantsStageVue: View {
    let modele: AppModele
    let stageId: String
    @State private var demandes: [AvenantStage] = []
    @State private var motif = ""
    @State private var erreur: String?
    @State private var enCours = false
    @State private var cle = UUID().uuidString

    var body: some View {
        Form {
            ForEach(demandes) { a in
                Ligne(titre: OffresStage.etatAvenant(a.etat), detail: [a.motif, a.reponse].compactMap { $0 }.joined(separator: " · "))
            }
            TextField("Ce qui doit changer, et pourquoi", text: $motif, axis: .vertical)
            Button("Envoyer la demande") { Task { await envoyer() } }
                .disabled(enCours || motif.trimmingCharacters(in: .whitespaces).isEmpty)
            if let e = erreur { MessageErreur(texte: e) }
        }
        .navigationTitle("Changement de stage")
        .task { await charger() }
    }

    @MainActor
    private func charger() async {
        do {
            demandes = try await modele.client!.avenantsStage().filter { $0.stageId == stageId }
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            erreur = error.localizedDescription
        }
    }

    @MainActor
    private func envoyer() async {
        enCours = true
        erreur = nil
        do {
            try await modele.client!.demanderAvenantStage(stageId, motif: motif, cle: cle)
            motif = ""
            cle = UUID().uuidString
            await charger()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            erreur = error.localizedDescription
        }
        enCours = false
    }
}
#endif
