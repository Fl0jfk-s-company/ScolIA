#if os(iOS)
import ScolIACore
import SwiftUI

// Socle 13 : objets confisqués, notés sur le vif puis rendus.

let ecranConfiscations = EcranDeclare(.confiscations) { EcranConfiscations(modele: $0.modele, peutConfisquer: $0.espace.punit) }

struct EcranConfiscations: View {
    let modele: AppModele
    let peutConfisquer: Bool
    @State private var eleve: EleveCherche?
    @State private var objet = "telephone"
    @State private var remise = "eleve_fin_journee"
    @State private var description = ""
    @State private var erreur: String?
    @State private var version = 0
    @State private var envoi = false
    @State private var aRendre: ObjetConfisque?

    var body: some View {
        List {
            if peutConfisquer {
                Section("Élève") { ChoixEleve(modele: modele, eleve: $eleve, prefixe: "confiscation") }
                Section("Objet") {
                    Picker("Objet", selection: $objet) {
                        ForEach(Confiscations.objets, id: \.0) { code, libelle in Text(libelle).tag(code) }
                    }
                    Picker("Sera rendu", selection: $remise) {
                        ForEach(Confiscations.remises, id: \.0) { code, libelle in Text(libelle).tag(code) }
                    }
                    TextField(Confiscations.descriptionObligatoire(objet) ? "Description" : "Description (facultatif)", text: $description, axis: .vertical)
                    if let e = erreur { MessageErreur(texte: e) }
                    Button("Noter la confiscation") { Task { await noter() } }.disabled(envoi)
                }
            } else if let e = erreur {
                MessageErreur(texte: e)
            }
            Section("À rendre") {
                Chargeur(modele: modele, cle: "confiscations#\(version)", charger: {
                    Lecture(valeur: try await modele.client!.objetsConfisques(), horsLigne: false, horodatage: Date())
                }) { liste, _ in
                    if liste.isEmpty { Text("Aucun objet en attente.") }
                    ForEach(liste) { o in
                        VStack(alignment: .leading) {
                            Text("\(o.eleveNom) · \(Confiscations.libelleObjet(o.objet))").font(.subheadline.bold())
                            Text([o.description, "le \(Individu.dateHeure(o.confisqueLe))", Confiscations.libelleRemise(o.remisePrevue)].compactMap { $0 }.joined(separator: " · "))
                            Button("Rendre") { aRendre = o }.buttonStyle(.borderless)
                        }
                    }
                }
            }
        }
        .navigationTitle("Objets confisqués")
        .masqueSiCapture()
        .confirmationDialog("Objet rendu ?", isPresented: Binding(get: { aRendre != nil }, set: { if !$0 { aRendre = nil } }),
                            titleVisibility: .visible, presenting: aRendre) { o in
            Button("Rendre") { Task { await rendre(o) } }
            Button("Annuler", role: .cancel) {}
        } message: { o in Text("\(Confiscations.libelleObjet(o.objet)) de \(o.eleveNom). \(Confiscations.libelleRemise(o.remisePrevue)).") }
    }

    @MainActor
    private func noter() async {
        erreur = Confiscations.erreur(eleveId: eleve?.id, objet: objet, description: description)
        guard erreur == nil, let e = eleve else { return }
        let d = description.trimmingCharacters(in: .whitespacesAndNewlines)
        let corps = SaisieConfiscation(eleveId: e.id, objet: objet, description: d.isEmpty ? nil : d, remisePrevue: remise)
        envoi = true
        defer { envoi = false }
        erreur = await executerGeste(modele, coupure: Confiscations.messageCoupure) {
            try await modele.cles.executer(Confiscations.intention(corps)) { (k: String) in try await modele.client!.confisquerObjet(corps, cle: k) }
            eleve = nil
            description = ""
        }
        version += 1
    }

    @MainActor
    private func rendre(_ o: ObjetConfisque) async {
        erreur = await executerGeste(modele, coupure: Confiscations.messageCoupure) {
            try await modele.cles.executer("confiscation-rendre:\(o.id):\(o.remisePrevue)") { (k: String) in
                try await modele.client!.rendreObjet(o.id, aQui: o.remisePrevue, cle: k)
            }
        }
        version += 1
    }
}
#endif
