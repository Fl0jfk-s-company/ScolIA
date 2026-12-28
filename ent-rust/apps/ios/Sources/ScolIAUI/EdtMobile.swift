#if os(iOS)
import ScolIACore
import SwiftUI

let ecranEdtDemain = EcranDeclare(.edtDemain) { EcranDemain(modele: $0.modele) }

private func frais<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

private func jourDeLAppareil() -> String {
    let f = DateFormatter()
    f.calendar = Calendar(identifier: .iso8601)
    f.locale = Locale(identifier: "en_US_POSIX")
    f.dateFormat = "yyyy-MM-dd"
    return f.string(from: Date())
}

/// Semaine avec ses changements, miroir de `MaSemaine`. `eleveId` nul : la sienne (personnel).
struct MaSemaine: View {
    let modele: AppModele
    let moi: String
    var eleveId: String?
    @State private var decalage = 0

    var body: some View {
        let lundi = EdtMobile.lundi(jourDeLAppareil(), decalage: decalage)
        List {
            if let id = eleveId { ChangementsEdtSection(modele: modele, eleveId: id) }
            HStack {
                Button("Précédente") { decalage -= 1 }.accessibilityIdentifier("semaine-avant")
                Button("Cette semaine") { decalage = 0 }.disabled(decalage == 0)
                Button("Suivante") { decalage += 1 }.accessibilityIdentifier("semaine-apres")
            }
            // Sans style explicite, une ligne de liste déclenche tous ses boutons à la fois.
            .buttonStyle(.bordered)
            Chargeur(modele: modele, cle: "semaine-\(eleveId ?? "moi")-\(lundi)", charger: { try await charger(lundi) }) { v, _ in
                semaine(v.0, v.1)
            }
        }
    }

    private func charger(_ lundi: String) async throws -> Lecture<(SemaineEdt, [ChangementEdt])> {
        let l = try await modele.lecteur!.lire(EdtMobile.cheminSemaine(lundi, eleveId: eleveId), SemaineEdt.self)
        var changements: [ChangementEdt] = []
        // Les changements ne servent qu'à signaler une salle changée : leur échec ne masque pas la semaine.
        if let id = eleveId, !l.horsLigne {
            do {
                changements = try await modele.client!.changementsEdt(eleveId: id, du: lundi, au: EdtMobile.ajouter(lundi, 6))
            } catch ErreurApi.nonAuthentifie {
                throw ErreurApi.nonAuthentifie
            } catch is ErreurApi {
            }
        }
        return Lecture(valeur: (l.valeur, changements), horsLigne: l.horsLigne, horodatage: l.horodatage)
    }

    @ViewBuilder
    private func semaine(_ s: SemaineEdt, _ changements: [ChangementEdt]) -> some View {
        Text("Semaine du \(AgendaMobile.titreJour(s.lundi))" + (s.semaineAb.map { " (semaine \($0))" } ?? ""))
            .font(.headline)
        let jours = EdtMobile.jours(s)
        if jours.isEmpty { Text("Aucun cours cette semaine.").accessibilityIdentifier("semaine-vide") }
        ForEach(jours, id: \.self) { j in
            Section(AgendaMobile.titreJour(j)) {
                if let f = s.joursFermes.first(where: { $0.jour == j }) { Text("Établissement fermé : \(f.libelle)") }
                if s.joursStage?.contains(j) == true { Text("En stage : pas de cours.") }
                if let a = s.joursAccueil?.first(where: { $0.jour == j }) { Text(a.libelle) }
                ForEach(Array(EdtMobile.seancesDu(s, j).enumerated()), id: \.offset) { _, x in
                    Ligne(titre: EdtMobile.titreSeance(x),
                          detail: [EdtMobile.changement(x, moi: moi, changements: changements),
                                   EdtMobile.detailSeance(x, personnel: eleveId == nil)]
                            .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · "))
                        .strikethrough(EdtMobile.sansCours(x))
                }
            }
        }
    }
}

struct EcranDemain: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "edt-demain", charger: { frais(try await modele.client!.edtDemain()) }) { t, _ in
                Section(AgendaMobile.titreJour(t.jour)) {
                    Ligne(titre: "Intervenants absents", droite: "\(t.intervenantsAbsents.count)")
                    Ligne(titre: "Remplacements à faire", droite: "\(t.remplacementsAFaire)")
                    Ligne(titre: "Remplacements faits", droite: "\(t.remplacementsFaits)")
                    Ligne(titre: "Salles fermées", droite: "\(t.sallesFermees.count)")
                    Ligne(titre: "Séances à déplacer (salles fermées)",
                          droite: "\(t.sallesFermees.reduce(0) { $0 + $1.nbSeancesADeplacer })")
                    Ligne(titre: "Changements", detail: EdtMobile.resumeChangements(t.changements))
                }
                Section("Séances non assurées") {
                    if t.seancesNonAssurees.isEmpty { Text("Aucune.") }
                    ForEach(Array(t.seancesNonAssurees.enumerated()), id: \.offset) { _, s in
                        Ligne(titre: "\(s.heureDebut.prefix(5))–\(s.heureFin.prefix(5)) · \(s.classe)",
                              detail: EdtMobile.raisonNonAssuree(s.raison))
                    }
                }
                Section("Permanence attendue") {
                    if t.permanences.isEmpty { Text("Aucune.") }
                    ForEach(Array(t.permanences.enumerated()), id: \.offset) { _, p in
                        Ligne(titre: "\(p.heureDebut.prefix(5))–\(p.heureFin.prefix(5))", droite: "\(p.effectif) élève(s)")
                    }
                }
            }
        }
        .navigationTitle("Demain")
    }
}

#endif
