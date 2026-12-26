#if os(iOS)
import ScolIACore
import SwiftUI

/// Compétences d'une évaluation : une liste par élève, un choix par élément. Le choix des éléments reste sur le web.
struct CompetencesEvaluationVue: View {
    let modele: AppModele
    let evaluationId: String
    @Environment(\.dismiss) private var fermer
    @State private var grille: GrilleCompetences?
    @State private var national: ReferentielNational?
    @State private var saisi: [String: String] = [:]
    @State private var erreur: String?
    @State private var info: String?
    @State private var occupe = false
    @State private var quitter = false

    private var modifiees: Int { grille.map { CompetencesEvaluation.modifications($0, saisi).count } ?? 0 }

    var body: some View {
        NavigationStack {
            List {
                if let e = erreur { MessageErreur(texte: e) }
                if let i = info { Text(i) }
                if let g = grille {
                    if g.elements.isEmpty { Text("Aucune compétence sur cette évaluation : choisissez-les depuis le web.") }
                    ForEach(g.eleves) { l in
                        Section("\(l.nom) \(l.prenom)") { cases(g, l) }
                    }
                } else if erreur == nil {
                    ProgressView()
                }
            }
            .navigationTitle(grille?.titre ?? "Compétences")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Fermer") { if modifiees == 0 { fermer() } else { quitter = true } }.disabled(occupe) }
                ToolbarItem(placement: .confirmationAction) {
                    let n = modifiees
                    Button(n == 0 ? "Enregistrer" : "Enregistrer (\(n))") { enregistrer() }
                        .disabled(n == 0 || occupe || grille?.peutSaisir != true)
                }
            }
        }
        .task { await charger() }
        .interactiveDismissDisabled(occupe || modifiees > 0)
        .confirmationDialog("\(modifiees) case(s) modifiée(s) seront perdues.", isPresented: $quitter, titleVisibility: .visible) {
            Button("Quitter sans enregistrer", role: .destructive) { fermer() }
            Button("Rester", role: .cancel) {}
        }
    }

    @ViewBuilder private func cases(_ g: GrilleCompetences, _ l: LigneCompetences) -> some View {
        if let m = l.empeche {
            Text(CompetencesEvaluation.libelleEmpeche(m))
        } else {
            ForEach(l.cases, id: \.elementId) { c in
                let cle = "\(l.eleveId)|\(c.elementId)"
                let element = g.elements.first { $0.id == c.elementId }
                let options = CompetencesEvaluation.options(national?.echelles.first { $0.code == c.echelleCode }, actuelle: CompetencesEvaluation.valeur(c))
                Picker("\(element?.code ?? "") \(element?.libelle ?? "")", selection: Binding(
                    get: { saisi[cle] ?? CompetencesEvaluation.valeur(c) },
                    set: { saisi[cle] = $0 }
                )) {
                    ForEach(options, id: \.valeur) { Text($0.libelle).tag($0.valeur) }
                }
                .disabled(!g.peutSaisir || !l.saisieOuverte || occupe)
            }
        }
    }

    @MainActor private func charger() async {
        do {
            let n = try await modele.client!.competencesNational()
            let g = try await modele.client!.competencesEvaluation(evaluationId)
            national = n
            grille = g
        } catch ErreurApi.nonAuthentifie { modele.sessionPerdue() } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch { erreur = error.localizedDescription }
    }

    private func enregistrer() {
        guard let g = grille else { return }
        let saisies = CompetencesEvaluation.modifications(g, saisi)
        occupe = true
        Task { @MainActor in
            defer { occupe = false }
            erreur = nil
            do {
                grille = try await modele.client!.saisirCompetencesEvaluation(evaluationId, SaisirColonnesBody(saisies: saisies))
                saisi = [:]
                info = "\(saisies.count) case(s) enregistrée(s)."
            } catch ErreurApi.nonAuthentifie { modele.sessionPerdue() } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch { erreur = error.localizedDescription }
        }
    }
}
#endif
