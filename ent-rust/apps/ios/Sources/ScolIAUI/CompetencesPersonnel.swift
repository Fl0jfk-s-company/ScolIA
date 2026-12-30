#if os(iOS)
import ScolIACore
import SwiftUI

// Compétences (socle 22, C10 avec C7), miroir de `CompetencesPersonnel.kt` (écrans). Mêmes règles que le web : le serveur décide de tout
// (droit, période, échelle) ; jamais de cache hors ligne ; contenu masqué pendant une recopie d'écran.

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Écran du module (registre).
let ecranPositionnerCompetences = EcranDeclare(.positionnerCompetences) { ChoixEleveCompetences(modele: $0.modele) }

// MARK: - Personnel : choisir un élève

private struct ChoixEleveCompetences: View {
    let modele: AppModele
    @State private var saisie = ""
    @State private var terme = ""
    @State private var decalage = 0

    var body: some View {
        List {
            NavigationLink("Saisie rapide de toute une classe") { SaisieRapideCompetences(modele: modele) }
                .accessibilityIdentifier("competences-rapide")
            Section {
                Text("Vous ne voyez que les élèves que vous avez le droit d'évaluer.").font(Academie.police(.subheadline))
                TextField("Nom ou prénom", text: $saisie)
                    .textInputAutocapitalization(.words)
                    .autocorrectionDisabled()
                    .accessibilityIdentifier("competences-recherche")
                if !FicheEleve.termeRecevable(saisie) { Text("Au moins deux caractères.").font(Academie.police(.caption)).foregroundStyle(.red) }
                Button("Rechercher") {
                    if FicheEleve.termeRecevable(saisie) { terme = saisie.trimmingCharacters(in: .whitespaces); decalage = 0 }
                }
                .accessibilityIdentifier("competences-chercher")
            }
            Chargeur(modele: modele, cle: "competences-eleves|\(terme)|\(decalage)", charger: {
                do { return direct(try await modele.client!.listerEleves(terme, decalage: decalage)) }
                catch ErreurApi.interdit { return direct(EleveListe()) }
            }) { l, _ in
                Text(FicheEleve.resume(l)).font(Academie.police(.subheadline))
                ForEach(l.eleves) { e in
                    NavigationLink {
                        SuiviEleveCompetences(modele: modele, eleve: e)
                    } label: {
                        Ligne(titre: FicheEleve.nomComplet(e), detail: e.classe)
                    }
                }
                HStack {
                    if l.decalage > 0 { Button("Précédents") { decalage = max(0, decalage - FicheEleve.page) } }
                    if FicheEleve.encore(l) { Button("Suivants") { decalage += FicheEleve.page } }
                }
                .buttonStyle(.bordered)
            }
        }
        .navigationTitle("Compétences des élèves")
        .masqueSiCapture()
    }
}

// MARK: - Personnel : un élève

private struct SuiviEleveCompetences: View {
    let modele: AppModele
    let eleve: EleveLigne
    @State private var version = 0
    @State private var aAnnuler: Positionnement?

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "competences-\(eleve.id)-\(version)", charger: {
                // 403 et 404 : même message, sans dire si l'élève existe.
                do { return direct(Optional(CompetencesPersonnel.classer(try await modele.client!.competencesPositionnements(eleve.id)))) }
                catch ErreurApi.interdit { return direct(Optional<[Positionnement]>.none) }
                catch ErreurApi.introuvable { return direct(Optional<[Positionnement]>.none) }
            }) { liste, _ in
                if let liste {
                    if liste.isEmpty { Text("Aucun positionnement pour cet élève.") }
                    ForEach(liste) { p in
                        VStack(alignment: .leading) {
                            Ligne(titre: CompetencesPersonnel.phrasePersonnel(p, dateFr: dateFr), detail: "Version \(p.version)")
                            if CompetencesPersonnel.estActif(p) {
                                Button("Annuler", role: .destructive) { aAnnuler = p }
                                    .buttonStyle(.bordered)
                                    .accessibilityLabel("Annuler : \(p.elementLibelle)")
                            }
                        }
                    }
                } else {
                    Text("Information non disponible.")
                }
            }
            Section("Positionner l'élève") {
                FormulairePositionner(modele: modele, eleveId: eleve.id) { version += 1 }
            }
        }
        .navigationTitle(FicheEleve.nomComplet(eleve))
        .sheet(item: $aAnnuler) { p in
            AnnulationPositionnement(modele: modele, p: p) { aAnnuler = nil; version += 1 }
        }
        .masqueSiCapture()
    }
}

private struct AnnulationPositionnement: View {
    let modele: AppModele
    let p: Positionnement
    let fait: () -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var motif = ""
    @State private var erreur: String?
    @State private var envoi = false

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    Text("Rien n'est supprimé : le positionnement reste lisible, marqué annulé.")
                    Picker("Motif", selection: $motif) {
                        Text("Choisir un motif…").tag("")
                        ForEach(CompetencesPersonnel.motifsAnnulation, id: \.self) { Text(CompetencesPersonnel.libelleMotifAnnulation($0)).tag($0) }
                    }
                }
                if let erreur { Text(erreur).foregroundStyle(.red) }
                Button("Annuler ce positionnement", role: .destructive) {
                    if motif.isEmpty { erreur = "Choisissez un motif : une annulation en a toujours un."; return }
                    envoi = true
                    erreur = nil
                    Task { @MainActor in
                        defer { envoi = false }
                        do {
                            _ = try await modele.cles.executer(CompetencesPersonnel.intentionAnnulation(p.id, motif: motif)) { k in
                                try await modele.client!.annulerPositionnement(p.id, motif: motif, cle: k)
                            }
                            fait()
                        } catch ErreurApi.nonAuthentifie {
                            modele.sessionPerdue()
                        } catch ErreurApi.appliTropAncienne(let m) {
                            modele.miseAJourRequise = m
                        } catch ErreurApi.horsLigne {
                            erreur = CompetencesPersonnel.messageCoupure
                        } catch {
                            erreur = error.localizedDescription
                        }
                    }
                }
                .disabled(envoi)
            }
            .navigationTitle("Annuler « \(p.elementLibelle) »")
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Retour") { dismiss() } } }
        }
    }
}

// MARK: - Personnel : saisie rapide (un élément, un geste par élève, CMP-120)

private struct SaisieRapideCompetences: View {
    let modele: AppModele
    @State private var coursId = ""
    @State private var referentielId = ""
    @State private var elementId = ""
    @State private var echelleClasse = "maitrise"

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "competences-cours", charger: {
                let cours = try await modele.client!.competencesCours()
                let refs = try await modele.client!.competencesReferentiels().filter { CompetencesPersonnel.versionEnVigueur($0) != nil }
                return direct((cours, refs, try await modele.client!.competencesNational().echelles))
            }) { donnees, _ in
                let (cours, referentiels, echelles) = donnees
                if cours.isEmpty {
                    Text("Aucun cours ne vous est attribué aujourd'hui.")
                } else {
                    Picker("Cours", selection: $coursId) {
                        Text("Choisir un cours…").tag("")
                        ForEach(cours) { Text("\($0.cibleCode) — \($0.libelle)").tag($0.id) }
                    }
                    Picker("Référentiel", selection: $referentielId) {
                        Text("Choisir un référentiel…").tag("")
                        ForEach(referentiels) { Text("\($0.code) — \($0.libelle)").tag($0.id) }
                    }
                    .onChange(of: referentielId) { _, _ in elementId = "" }
                    if let r = referentiels.first(where: { $0.id == referentielId }), let v = CompetencesPersonnel.versionEnVigueur(r) {
                        Chargeur(modele: modele, cle: "competences-rapide-version-\(v.id)", charger: {
                            direct(CompetencesPersonnel.elementsPositionnables(try await modele.client!.competencesVersion(v.id)))
                        }) { elements, _ in
                            Picker("Élément observé", selection: $elementId) {
                                Text("Choisir un élément…").tag("")
                                ForEach(elements) { Text("\($0.code) — \($0.libelleOfficiel)").tag($0.id) }
                            }
                        }
                    }
                    if !coursId.isEmpty && !elementId.isEmpty {
                        Chargeur(modele: modele, cle: "competences-rapide-\(coursId)-\(elementId)", charger: {
                            let propre = try await modele.client!.competencesEchelleElement(elementId).echelle
                            return direct((propre, try await modele.client!.competencesCoursEleves(coursId)))
                        }) { donnees, _ in
                            let (propre, eleves) = donnees
                            let imposee = CompetencesPersonnel.echelleImposee(echelles, propre: propre)
                            if imposee == nil {
                                Picker("Échelle de l'année", selection: $echelleClasse) {
                                    ForEach(echelles, id: \.code) { Text($0.libelle).tag($0.code) }
                                }
                            }
                            Text("Un geste enregistre aussitôt ; un second le corrige.").font(Academie.police(.caption))
                            if eleves.isEmpty { Text("Aucun élève de ce cours à évaluer.") }
                            if let echelle = imposee ?? echelles.first(where: { $0.code == echelleClasse }) {
                                ForEach(eleves) { e in
                                    LigneRapide(modele: modele, eleve: e, elementId: elementId, niveaux: CompetencesPersonnel.niveauxTries(echelle))
                                        .id("\(e.id)-\(elementId)")
                                }
                            }
                        }
                    }
                }
            }
        }
        .navigationTitle("Saisie rapide")
        .masqueSiCapture()
    }
}

private struct LigneRapide: View {
    let modele: AppModele
    let eleve: EleveCours
    let elementId: String
    let niveaux: [NiveauEchelle]
    @State private var fait = ""
    @State private var erreur: String?
    @State private var envoi = false

    var body: some View {
        VStack(alignment: .leading) {
            Text("\(eleve.nom) \(eleve.prenom)").font(Academie.police(.headline))
            ScrollView(.horizontal) {
                HStack {
                    ForEach(niveaux, id: \.code) { n in
                        Button(fait == n.code ? "✓ \(n.libelle)" : n.libelle) { enregistrer(n.code) }
                            .buttonStyle(.bordered)
                            .disabled(envoi)
                            .accessibilityLabel("\(eleve.nom) \(eleve.prenom) : \(n.libelle)")
                            .accessibilityAddTraits(fait == n.code ? .isSelected : [])
                    }
                }
            }
            if let erreur { Text(erreur).font(Academie.police(.caption)).foregroundStyle(.red) }
        }
    }

    private func enregistrer(_ niveau: String) {
        let corps = PositionnerBody(eleveId: eleve.eleveId, elementId: elementId, date: nil, statut: CompetencesPersonnel.statutPositionne, niveau: niveau, motif: nil)
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            do {
                _ = try await modele.cles.executer(CompetencesPersonnel.intention(corps)) { k in try await modele.client!.positionner(corps, cle: k) }
                fait = niveau
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch ErreurApi.horsLigne {
                erreur = CompetencesPersonnel.messageCoupure
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

// MARK: - Personnel : positionner

private struct FormulairePositionner: View {
    let modele: AppModele
    let eleveId: String
    let apres: () -> Void
    @State private var referentielId = ""
    @State private var elementId = ""
    @State private var statut = CompetencesPersonnel.statutPositionne
    @State private var echelleClasse = "maitrise"
    @State private var niveau = ""
    @State private var motif = ""
    @State private var propre: String?
    @State private var erreurs: [String: String] = [:]
    @State private var erreur: String?
    @State private var message: String?
    @State private var envoi = false

    var body: some View {
        Chargeur(modele: modele, cle: "competences-referentiels", charger: {
            let national = try await modele.client!.competencesNational()
            let refs = try await modele.client!.competencesReferentiels().filter { CompetencesPersonnel.versionEnVigueur($0) != nil }
            return direct((national.echelles, refs))
        }) { donnees, _ in
            let (echelles, referentiels) = donnees
            if referentiels.isEmpty {
                Text("Aucun référentiel en vigueur : demandez à la direction d'en publier un.")
            } else {
                Picker("Référentiel", selection: $referentielId) {
                    Text("Choisir un référentiel…").tag("")
                    ForEach(referentiels) { Text("\($0.code) — \($0.libelle)").tag($0.id) }
                }
                .onChange(of: referentielId) { _, _ in elementId = ""; niveau = ""; propre = nil }
                if let r = referentiels.first(where: { $0.id == referentielId }), let v = CompetencesPersonnel.versionEnVigueur(r) {
                    Chargeur(modele: modele, cle: "competences-version-\(v.id)", charger: {
                        direct(CompetencesPersonnel.elementsPositionnables(try await modele.client!.competencesVersion(v.id)))
                    }) { elements, _ in
                        if elements.isEmpty { Text("Cette version ne contient aucun élément à positionner.") }
                        Picker("Élément", selection: $elementId) {
                            Text("Choisir un élément…").tag("")
                            ForEach(elements) { Text("\($0.code) — \($0.libelleOfficiel)").tag($0.id) }
                        }
                        .onChange(of: elementId) { _, nouveau in niveau = ""; Task { await lireEchelle(nouveau) } }
                    }
                }
                if let e = erreurs["element"] { Text(e).font(Academie.police(.caption)).foregroundStyle(.red) }
                Picker("Statut", selection: $statut) {
                    ForEach(CompetencesPersonnel.statutsSaisie, id: \.self) { Text(CompetencesPersonnel.libelleStatut($0)).tag($0) }
                }
                .onChange(of: statut) { _, _ in niveau = ""; motif = "" }
                Text("« Absent » et « dispensé » viennent de l'évaluation : ils ne se saisissent pas ici.").font(Academie.police(.caption))
                if let e = erreurs["statut"] { Text(e).font(Academie.police(.caption)).foregroundStyle(.red) }

                if statut == CompetencesPersonnel.statutPositionne && !elementId.isEmpty {
                    let imposee = CompetencesPersonnel.echelleImposee(echelles, propre: propre)
                    Text(CompetencesPersonnel.aideEchelle(imposee)).font(Academie.police(.caption))
                    if imposee == nil {
                        Picker("Échelle de l'année", selection: $echelleClasse) {
                            ForEach(echelles, id: \.code) { Text($0.libelle).tag($0.code) }
                        }
                        .onChange(of: echelleClasse) { _, _ in niveau = "" }
                    }
                    if let echelle = imposee ?? echelles.first(where: { $0.code == echelleClasse }) {
                        Picker("Niveau", selection: $niveau) {
                            Text("Choisir un niveau…").tag("")
                            ForEach(CompetencesPersonnel.niveauxTries(echelle), id: \.code) { Text($0.libelle).tag($0.code) }
                        }
                    }
                    if let e = erreurs["niveau"] { Text(e).font(Academie.police(.caption)).foregroundStyle(.red) }
                }
                if statut == CompetencesPersonnel.statutNonEvaluable {
                    Picker("Motif interne", selection: $motif) {
                        Text("Choisir un motif…").tag("")
                        ForEach(CompetencesPersonnel.motifsNonEvaluable, id: \.self) { Text(CompetencesPersonnel.libelleMotifNonEvaluable($0)).tag($0) }
                    }
                    Text("Visible de l'équipe seulement : ni la famille ni l'élève ne le voient.").font(Academie.police(.caption))
                    if let e = erreurs["motif"] { Text(e).font(Academie.police(.caption)).foregroundStyle(.red) }
                }
                if let erreur { Text(erreur).foregroundStyle(.red) }
                if let message { Text(message) }
                Button("Enregistrer le positionnement") { enregistrer() }
                    .disabled(envoi)
                    .accessibilityIdentifier("competences-enregistrer")
            }
        }
    }

    /// Échelle propre de l'élément (CECRL, LSL, acquis : C7) ; en cas d'erreur de lecture, l'échelle de l'année reste proposée.
    private func lireEchelle(_ element: String) async {
        guard !element.isEmpty else { propre = nil; return }
        propre = try? await modele.client!.competencesEchelleElement(element).echelle
    }

    private func enregistrer() {
        let saisie = CompetencesPersonnel.verifier(eleveId: eleveId, elementId: elementId.isEmpty ? nil : elementId, statut: statut, niveau: niveau, motif: motif,
                                          aujourdhui: Self.aujourdhui())
        erreurs = saisie.erreurs
        guard let corps = saisie.corps else { return }
        envoi = true
        erreur = nil
        message = nil
        Task { @MainActor in
            defer { envoi = false }
            do {
                let r = try await modele.cles.executer(CompetencesPersonnel.intention(corps)) { k in try await modele.client!.positionner(corps, cle: k) }
                message = r.version > 1 ? "Positionnement corrigé (version \(r.version))." : "Positionnement enregistré."
                niveau = ""
                motif = ""
                apres()
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch ErreurApi.horsLigne {
                erreur = CompetencesPersonnel.messageCoupure
            } catch {
                erreur = error.localizedDescription
            }
        }
    }

    private static func aujourdhui() -> String {
        let f = DateFormatter()
        f.calendar = Calendar(identifier: .gregorian)
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = "yyyy-MM-dd"
        return f.string(from: Date())
    }
}
#endif
