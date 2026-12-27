#if os(iOS)
import ScolIACore
import SwiftUI

/// « Noter un fait » d'une ligne d'appel (discipline, socle 13, lot D1), miroir d'`NoterFait.kt` : le professeur note en
/// quelques secondes une observation positive ou à signaler sur un élève de sa portée. Le serveur décide (droit, portée,
/// texte visible de la famille) ; rien n'est gardé hors ligne, et la clé d'intention évite un double enregistrement
/// après une coupure. Incidents, punitions et sanctions restent sur le web (D-003).
struct BoutonObservation: View {
    let modele: AppModele
    let eleveId: String
    let nom: String
    @State private var ouvert = false

    var body: some View {
        Button("Noter un fait") { ouvert = true }
            .buttonStyle(.borderless)
            .accessibilityIdentifier("observation-\(eleveId)")
            .sheet(isPresented: $ouvert) { FormulaireObservation(modele: modele, eleveId: eleveId, nom: nom) { ouvert = false } }
    }
}

private enum Visibilite: String, CaseIterable, Identifiable {
    case reglage, oui, non
    var id: String { rawValue }
    var libelle: String {
        switch self {
        case .reglage: return "Réglage de l'établissement"
        case .oui: return "Oui"
        case .non: return "Non"
        }
    }
    var valeur: Bool? {
        switch self {
        case .reglage: return nil
        case .oui: return true
        case .non: return false
        }
    }
}

private struct FormulaireObservation: View {
    let modele: AppModele
    let eleveId: String
    let nom: String
    let fermer: () -> Void
    @State private var sens: NoterFait.Sens = .positive
    @State private var texte = ""
    @State private var categorie: String?
    @State private var visibilite: Visibilite = .reglage
    @State private var categories: [CategorieFait] = []
    @State private var tente = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var fait = false

    private var erreurTexte: String? { NoterFait.erreurTexte(texte) }

    var body: some View {
        NavigationStack {
            Form {
                if fait {
                    Section { Text("Le fait est enregistré pour \(nom).") }
                } else {
                    Section {
                        Picker("Sens", selection: $sens) {
                            ForEach(NoterFait.Sens.allCases, id: \.self) { Text($0.libelle).tag($0) }
                        }
                        .pickerStyle(.segmented)
                        if !categories.isEmpty {
                            Picker("Catégorie (facultatif)", selection: $categorie) {
                                Text("Aucune").tag(String?.none)
                                ForEach(categories) { Text($0.libelle).tag(Optional($0.id)) }
                            }
                        }
                    }
                    Section("Ce que tu as constaté") {
                        TextField("Un fait, sans jugement", text: $texte, axis: .vertical)
                            .lineLimit(3...6)
                            .accessibilityIdentifier("observation-texte")
                        Text(tente ? (erreurTexte ?? "") : "\(texte.trimmingCharacters(in: .whitespacesAndNewlines).count)/\(NoterFait.texteMax)")
                            .font(Academie.police(.footnote))
                            .foregroundStyle(tente && erreurTexte != nil ? .red : .secondary)
                    }
                    Section("Visible de la famille ?") {
                        Picker("Visible de la famille", selection: $visibilite) {
                            ForEach(Visibilite.allCases) { Text($0.libelle).tag($0) }
                        }
                        Text(NoterFait.confirmation(sens: sens, visibleFamille: visibilite.valeur, nom: nom)).font(Academie.police(.footnote))
                    }
                    if let e = erreur { Section { MessageErreur(texte: e) } }
                }
            }
            .navigationTitle(fait ? "Fait noté" : "Noter un fait")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(fait ? "Fermer" : "Annuler") { fermer() }.disabled(envoi) }
                if !fait {
                    ToolbarItem(placement: .confirmationAction) { Button("Noter") { Task { await envoyer() } }.disabled(envoi) }
                }
            }
            .task {
                categories = NoterFait.categories((try? await modele.client!.categoriesDiscipline()) ?? [])
            }
        }
    }

    @MainActor
    private func envoyer() async {
        tente = true
        guard let corps = NoterFait.corps(eleveId: eleveId, sens: sens, categorieId: categorie, texte: texte, visibleFamille: visibilite.valeur) else { return }
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            _ = try await modele.cles.executer(NoterFait.intention(corps)) { k in try await modele.client!.noterFait(corps, cle: k) }
            fait = true
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = NoterFait.messageCoupure
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
