#if os(iOS)
import ScolIACore
import SwiftUI

let ecranSortiesAnticipees = EcranDeclare(.sortiesAnticipees) { EcranSortiesAnticipees(modele: $0.modele) }
let ecranHeuresPeriscolaire = EcranDeclare(.heuresPeriscolaire) { EcranHeuresPeriscolaire(modele: $0.modele) }
let ecranRemarquesRepas = EcranDeclare(.remarquesRepas) { EcranRemarquesRepas(modele: $0.modele) }

// Miroir de `GestesPersonnel.kt`.

private func lu<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

private func siOuvert<T>(_ lire: () async throws -> T) async throws -> T? {
    do { return try await lire() } catch ErreurApi.interdit { return nil } catch ErreurApi.introuvable { return nil }
}

private func aujourdhuiIso() -> String {
    let f = DateFormatter()
    f.locale = Locale(identifier: "en_US_POSIX")
    f.dateFormat = "yyyy-MM-dd"
    return f.string(from: Date())
}

private func ilYASixMois() -> String {
    let f = DateFormatter()
    f.locale = Locale(identifier: "en_US_POSIX")
    f.dateFormat = "yyyy-MM-dd"
    return f.string(from: Date().addingTimeInterval(-183 * 86_400))
}

struct EcranSortiesAnticipees: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "sorties-anticipees", charger: { () async throws -> Lecture<[SortieAnticipee]?> in
                return lu(try await siOuvert { try await modele.client!.sortiesAnticipees() })
            }) { l, _ in
                if let l {
                    if l.isEmpty { Text("Aucune journée écourtée aujourd'hui.") }
                    ForEach(l) { s in
                        VStack(alignment: .leading) {
                            Ligne(titre: s.eleveLabel, detail: GestesPersonnel.detailSortie(s))
                            Text(s.motif).font(Academie.police(.footnote))
                        }
                    }
                } else {
                    Text("Information non disponible.")
                }
            }
        }
        .navigationTitle("Sorties anticipées")
    }
}

struct EcranHeuresPeriscolaire: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "heures-periscolaire", charger: { () async throws -> Lecture<[HeuresIntervenant]?> in
                let jour = aujourdhuiIso()
                return lu(try await siOuvert { try await modele.client!.heuresPeriscolaire(du: GestesPersonnel.debutAnnee(jour), au: jour) })
            }) { l, _ in
                if let l {
                    if l.isEmpty { Text("Aucune séance tenue depuis septembre.") }
                    ForEach(l) { h in Ligne(titre: h.nom, detail: GestesPersonnel.detailHeures(h)) }
                } else {
                    Text("Information non disponible.")
                }
            }
        }
        .navigationTitle("Heures de périscolaire")
    }
}

struct EcranRemarquesRepas: View {
    let modele: AppModele
    @State private var version = 0
    @State private var nature = "plainte"
    @State private var texte = ""

    var body: some View {
        List {
            Section("Nouvelle remarque") {
                Picker("Nature", selection: $nature) {
                    Text("Plainte").tag("plainte")
                    Text("Proposition").tag("proposition")
                }
                .pickerStyle(.segmented)
                TextField("Remarque entendue", text: $texte, axis: .vertical).frame(minHeight: 44)
                if let b = GestesPersonnel.remarque(nature, texte) {
                    BoutonEnvoi(modele: modele, id: "remarque-noter", libelle: "Noter",
                                intention: GestesPersonnel.intentionRemarque(b), fait: "Remarque notée.") { k in
                        try await modele.client!.noterRemarqueRepas(b, cle: k)
                        texte = ""
                        version += 1
                    }
                }
            }
            Chargeur(modele: modele, cle: "remarques-repas#\(version)", charger: { () async throws -> Lecture<[RemarqueRepas]?> in
                return lu(try await siOuvert { try await modele.client!.remarquesRepas(du: ilYASixMois(), au: aujourdhuiIso()) })
            }) { l, _ in
                if let l {
                    ForEach(l) { r in LigneRemarque(modele: modele, remarque: r) { version += 1 } }
                } else {
                    Text("Information non disponible.")
                }
            }
        }
        .navigationTitle("Remarques sur les repas")
    }
}

private struct LigneRemarque: View {
    let modele: AppModele
    let remarque: RemarqueRepas
    let fait: () -> Void
    @State private var suite: String

    init(modele: AppModele, remarque: RemarqueRepas, fait: @escaping () -> Void) {
        self.modele = modele
        self.remarque = remarque
        self.fait = fait
        _suite = State(initialValue: remarque.suite ?? "")
    }

    var body: some View {
        VStack(alignment: .leading) {
            Ligne(titre: "\(GestesPersonnel.libelleNature(remarque.nature)) du \(dateFr(remarque.jour))", detail: remarque.texte)
            TextField("Suite donnée", text: $suite, axis: .vertical).frame(minHeight: 44)
            if suite.trimmingCharacters(in: .whitespacesAndNewlines) != (remarque.suite ?? "") {
                BoutonEnvoi(modele: modele, id: "suite-envoi-\(remarque.id)", libelle: "Enregistrer la suite",
                            intention: GestesPersonnel.intentionSuite(remarque.id, suite), fait: "Suite enregistrée.") { k in
                    try await modele.client!.noterSuiteRemarque(remarque.id, suite, cle: k)
                    fait()
                }
            }
        }
    }
}

/// Fiche élève : rien n'apparaît sans le droit ou sans fait noté.
struct FaitsAccueilDeLEleve: View {
    let modele: AppModele
    let eleveId: String

    var body: some View {
        Chargeur(modele: modele, cle: "faits-accueil-\(eleveId)", charger: { () async throws -> Lecture<[FaitAccueil]> in
            let faits = try await siOuvert { try await modele.client!.faitsAccueil(eleveId) }
            return lu(faits ?? [])
        }) { faits, _ in
            if !faits.isEmpty {
                Section("Faits notés à l'accueil") {
                    ForEach(faits) { f in Ligne(titre: VoyagesGestes.dateHeure(f.survenuLe), detail: f.texte ?? "(texte effacé)") }
                }
            }
        }
    }
}

/// Les passages du jour et l'avis à la famille, sans détail médical.
struct PassagesDuJour: View {
    let modele: AppModele
    @State private var version = 0
    /// Gardé hors du chargeur : la liste se relit après l'avis et la ligne perd son bouton.
    @State private var compteRendu: String?

    var body: some View {
        List {
            if let compteRendu { Text(compteRendu).accessibilityAddTraits(.updatesFrequently).accessibilityIdentifier("avis-compte-rendu") }
            Chargeur(modele: modele, cle: "passages#\(version)", charger: { () async throws -> Lecture<[PassageJour]?> in
                return lu(try await siOuvert { try await modele.client!.passagesDuJour(aujourdhuiIso()) })
            }) { l, _ in
                if let l {
                    if l.isEmpty { Text("Aucun passage aujourd'hui.") }
                    ForEach(l) { p in
                        VStack(alignment: .leading) {
                            Ligne(titre: "\(p.prenom) \(p.nom)",
                                  detail: [p.classe, p.heureArrivee.map { String($0.prefix(5)) }].compactMap { $0 }.joined(separator: ", "),
                                  droite: GestesPersonnel.libelleInformation(p))
                            if GestesPersonnel.peutInformer(p) {
                                BoutonEnvoi(modele: modele, id: "informer-\(p.id)", libelle: "Informer la famille",
                                            intention: GestesPersonnel.intentionInformer(p.id), fait: "Demande traitée.") { k in
                                    let avis = try await modele.client!.informerFamillePassage(p.id, cle: k)
                                    compteRendu = "\(p.prenom) \(p.nom) : " + GestesPersonnel.compteRenduAvis(avis)
                                    version += 1
                                }
                            }
                        }
                    }
                } else {
                    Text("Information non disponible.")
                }
            }
        }
    }
}
#endif
