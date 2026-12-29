#if os(iOS)
import ScolIACore
import SwiftUI

/// Appel dicté (socle 12, AS13) : la phrase donne une proposition, la personne l'applique puis valide l'appel comme d'habitude.
/// Le bloc n'apparaît que si l'assistant est ouvert ; la phrase n'est ni conservée ni envoyée à un modèle.
struct DicteeAppelVue: View {
    let modele: AppModele
    let appelId: String
    let pointer: (MarqueDicteeIa) -> Void
    @State private var actif = false
    @State private var phrase = ""
    @State private var lu: PropositionAppelIa?
    @State private var erreur: String?
    @State private var envoi = false

    var body: some View {
        Section {
            if actif {
                DisclosureGroup("Dicter l'appel") {
                    TextField("Tous présents sauf…", text: $phrase, axis: .vertical)
                        .lineLimit(2...6).frame(minHeight: 44).accessibilityIdentifier("dictee-phrase")
                        .onChange(of: phrase) { _, _ in lu = nil }
                    Button("Lire la phrase") {
                        let t = String(phrase.trimmingCharacters(in: .whitespacesAndNewlines).prefix(AbsenceAnnoncee.phraseMax))
                        envoi = true; erreur = nil; lu = nil
                        Task {
                            do { lu = try await modele.client!.dicterAppelIa(appelId: appelId, texte: t) } catch { erreur = error.localizedDescription }
                            envoi = false
                        }
                    }
                    .disabled(phrase.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || envoi)
                    .frame(minHeight: 44).accessibilityIdentifier("dictee-lire")
                    if let erreur { Text(erreur).foregroundStyle(.red).accessibilityIdentifier("dictee-erreur") }
                    if let p = lu {
                        if let refus = p.refus { Text(AbsenceAnnoncee.refus(refus)).accessibilityIdentifier("dictee-refus") }
                        ForEach(p.marques) { m in Text(AppelDicte.libelle(m)) }
                        ForEach(AppelDicte.reste(p), id: \.self) { Text($0).foregroundStyle(.red) }
                        let applicables = AppelDicte.applicables(p)
                        if !applicables.isEmpty {
                            Button(applicables.count == 1 ? "Pointer cet élève" : "Pointer ces \(applicables.count) élèves") {
                                applicables.forEach(pointer); lu = nil; phrase = ""
                            }
                            .frame(minHeight: 44).accessibilityIdentifier("dictee-appliquer")
                        }
                    }
                }
            } else {
                // Une section vide ne déclencherait aucune tâche : ce repère invisible lit l'état de l'assistant.
                Color.clear.frame(height: 0).accessibilityHidden(true)
                    .task { actif = (try? await modele.client!.etatIa())?.actif ?? false }
            }
        }
    }
}
#endif
