#if os(iOS)
import ScolIACore
import SwiftUI

/// Exercices à correction automatique d'un travail (élève), ouverts depuis « À faire ». Miroir de `CahierExercices.kt`.
struct ExercicesDuTravailEcran: View {
    let modele: AppModele
    let travailId: String
    @State var courante: TentativeExercice?
    @State var appareil = ""
    @State var erreur: String?
    @State var occupe = false
    @State var rechargement = 0

    var body: some View {
        List {
            if let t = courante {
                Button("Autres exercices") {
                    courante = nil
                    rechargement += 1
                }
                PassationVue(modele: modele, depart: t, appareil: appareil)
                    .id(t.id)
            } else {
                Text("Le score affiché est une proposition, pas une note.").font(.footnote)
                if let erreur { MessageErreur(texte: erreur) }
                Chargeur(modele: modele, cle: "exercices-\(travailId)#\(rechargement)", charger: {
                    Lecture(valeur: try await modele.client!.exercicesDuTravail(travailId), horsLigne: false, horodatage: Date())
                }) { liste, _ in
                    if liste.isEmpty { Text("Aucun exercice en ligne pour ce travail.") }
                    ForEach(liste) { e in carte(e) }
                }
            }
        }
        .navigationTitle("Exercices en ligne")
    }

    private func carte(_ e: ExerciceEleve) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(e.titre).font(.headline)
            if !e.consigne.isEmpty { Text(e.consigne) }
            Text("\(e.nbQuestions) question(s) · \(ExercicesRegles.points(e.bareme)) · \(ExercicesRegles.tentatives(e))").font(.footnote)
            if let d = e.dureeAccordeeMin { Text("Durée accordée : \(d) minutes.").font(.footnote) }
            if let s = e.dernierScore { Text("Dernier score proposé : \(ExercicesRegles.score(s, e.bareme)).") }
            if let libelle = ExercicesRegles.action(e) {
                Button(libelle) { demarrer(e) }
                    .buttonStyle(.borderedProminent)
                    .disabled(occupe)
                    .accessibilityIdentifier("exercice-\(e.exerciceId)")
            }
        }
    }

    private func demarrer(_ e: ExerciceEleve) {
        occupe = true
        erreur = nil
        Task { @MainActor in
            defer { occupe = false }
            do {
                let jeton = UUID().uuidString.lowercased()
                courante = try await modele.client!.commencerExercice(travailId, e.exerciceId, appareil: jeton)
                appareil = jeton
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch is CancellationError {
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

private struct PassationVue: View {
    let modele: AppModele
    let appareil: String
    @State var tentative: TentativeExercice
    @State var saisies: [String: [ElementReponse]]
    @State var envoyees: [String: [ElementReponse]]
    @State var corrections: [String: CorrectionExercice]
    @State var erreur: String?
    /// Fin du temps accordé, calculée une fois : l'affichage et la relecture s'en déduisent, même si la ligne se recharge.
    @State var fin: Date?
    @State var confirmer = false
    @State var occupe = false
    @State var file: Task<Bool, Never>?

    init(modele: AppModele, depart: TentativeExercice, appareil: String) {
        self.modele = modele
        self.appareil = appareil
        let reponses = Dictionary(depart.reponses.map { ($0.questionId, $0.elements) }, uniquingKeysWith: { _, b in b })
        _tentative = State(initialValue: depart)
        _saisies = State(initialValue: reponses)
        _envoyees = State(initialValue: reponses)
        _corrections = State(initialValue: Dictionary(depart.corrections.map { ($0.questionId, $0) }, uniquingKeysWith: { _, b in b }))
        _fin = State(initialValue: depart.secondesRestantes.map { Date().addingTimeInterval(Double($0)) })
    }

    private var termine: Bool { tentative.termineeLe != nil }

    var body: some View {
        Group {
            Section {
                Text(tentative.titre).font(.headline)
                    .task(id: termine) { await attendreLaFin() }
                if !tentative.consigne.isEmpty { Text(tentative.consigne) }
                if termine {
                    if let s = tentative.scorePropose { Text("Score proposé : \(ExercicesRegles.score(s, tentative.bareme)).").font(.headline) }
                    Text("Exercice remis.")
                } else {
                    let n = ExercicesRegles.repondues(tentative.questions, saisies)
                    Text("\(n) réponse(s) sur \(tentative.questions.count)")
                    if let fin {
                        TimelineView(.periodic(from: .now, by: 1)) { c in
                            Text("Temps restant : \(ExercicesRegles.minuteur(Int64(fin.timeIntervalSince(c.date).rounded(.up))))")
                        }
                    }
                }
                if let erreur { MessageErreur(texte: erreur) }
            }
            ForEach(Array(tentative.questions.enumerated()), id: \.element.id) { i, q in
                Section("Question \(i + 1) · \(ExercicesRegles.points(q.points))") {
                    Text(q.enonce)
                    QuestionVue(q: q, elements: saisies[q.id] ?? [], actif: !termine && !occupe) { elements, toutDeSuite in
                        saisies[q.id] = elements
                        if toutDeSuite { envoyer(q.id) }
                    }
                    if !termine && ["courte", "numerique", "trous"].contains(q.type) {
                        let enregistre = saisies[q.id] != nil && saisies[q.id] == envoyees[q.id]
                        Button(enregistre ? "Enregistré" : "Enregistrer la réponse") { envoyer(q.id) }
                            .disabled(occupe || saisies[q.id] == nil || enregistre)
                    }
                    if let c = corrections[q.id] {
                        Text(ExercicesRegles.verdict(c)).font(.subheadline.bold())
                        ForEach(ExercicesRegles.corrige(q, c), id: \.self) { Text($0).font(.footnote) }
                    }
                }
            }
            if !termine {
                Button("Remettre l'exercice") { confirmer = true }
                    .disabled(occupe)
                    .accessibilityIdentifier("exercice-remettre")
                    .confirmationDialog("Remettre l'exercice ? La remise est définitive.", isPresented: $confirmer, titleVisibility: .visible) {
                        Button("Remettre") { remettre() }
                        Button("Continuer", role: .cancel) {}
                    }
            }
        }
    }

    /// Une écriture à la fois, dans l'ordre des gestes : la dernière saisie passe en dernier.
    @discardableResult
    private func envoyer(_ question: String) -> Task<Bool, Never> {
        let precedente = file
        let suite = Task { @MainActor () -> Bool in
            _ = await precedente?.value
            guard let elements = saisies[question], envoyees[question] != elements else { return true }
            return await prudemment {
                let r = try await modele.client!.repondreExercice(tentative.id, question, appareil: appareil, elements)
                envoyees[question] = elements
                if let c = r.correction { corrections[question] = c }
                erreur = nil
            }
        }
        file = suite
        return suite
    }

    private func remettre() {
        occupe = true
        Task { @MainActor in
            defer { occupe = false }
            var ok = true
            for q in tentative.questions { ok = await envoyer(q.id).value && ok }
            if ok {
                _ = await prudemment {
                    tentative = try await modele.client!.terminerExercice(tentative.id, appareil: appareil)
                    for c in tentative.corrections { corrections[c.questionId] = c }
                }
            }
        }
    }

    @MainActor
    private func attendreLaFin() async {
        guard !termine, let fin else { return }
        let attente = max(fin.timeIntervalSinceNow, 0)
        try? await Task.sleep(nanoseconds: UInt64(attente * 1_000_000_000))
        if Task.isCancelled || termine { return }
        _ = await prudemment {
            tentative = try await modele.client!.tentativeExercice(tentative.id)
            for c in tentative.corrections { corrections[c.questionId] = c }
        }
    }

    @MainActor
    private func prudemment(_ travail: () async throws -> Void) async -> Bool {
        do {
            try await travail()
            return true
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch is CancellationError {
        } catch {
            erreur = error.localizedDescription
        }
        return false
    }
}

/// La saisie selon le type de question. `change(elements, toutDeSuite)`.
private struct QuestionVue: View {
    let q: QuestionSujet
    let elements: [ElementReponse]
    let actif: Bool
    let change: ([ElementReponse], Bool) -> Void

    var body: some View {
        switch q.type {
        case "choix_unique", "vrai_faux", "choix_multiple":
            let multiple = q.type == "choix_multiple"
            let retenus = ExercicesRegles.choixRetenus(elements)
            ForEach(q.choix) { c in
                let pris = retenus.contains(c.id)
                Button {
                    let suite = multiple ? (pris ? retenus.filter { $0 != c.id } : retenus + [c.id]) : [c.id]
                    change(ExercicesRegles.elementsChoix(suite), true)
                } label: {
                    Label(c.libelle, systemImage: multiple ? (pris ? "checkmark.square.fill" : "square") : (pris ? "largecircle.fill.circle" : "circle"))
                }
                .disabled(!actif)
                .accessibilityAddTraits(pris ? .isSelected : [])
            }
        case "trous":
            let valeurs = ExercicesRegles.trousSaisis(q.nbTrous, elements)
            ForEach(valeurs.indices, id: \.self) { i in
                TextField("Trou \(i + 1)", text: Binding(get: { valeurs[i] }, set: { t in
                    var suite = valeurs
                    suite[i] = String(t.prefix(200))
                    change(ExercicesRegles.elementsTrous(suite), false)
                }))
                .disabled(!actif)
            }
        case "association":
            let paires = ExercicesRegles.paires(elements)
            ForEach(q.choix) { c in
                Picker(c.libelle, selection: Binding(get: { paires[c.id] ?? "" }, set: { v in
                    var suite = paires
                    suite[c.id] = v
                    change(ExercicesRegles.elementsAssociation(suite), true)
                })) {
                    Text("Choisir").tag("")
                    ForEach(q.propositions, id: \.self) { Text($0).tag($0) }
                }
                .disabled(!actif)
            }
        case "ordre":
            let positions = ExercicesRegles.positions(elements)
            ForEach(q.choix) { c in
                Picker("Position de : \(c.libelle)", selection: Binding(get: { positions[c.id] ?? 0 }, set: { n in
                    // La position reprise à un autre élément le laisse à replacer.
                    var suite = positions.filter { $0.value != n }
                    if n > 0 { suite[c.id] = n } else { suite[c.id] = nil }
                    if let e = ExercicesRegles.elementsOrdre(suite) { change(e, true) }
                })) {
                    Text("Choisir").tag(0)
                    ForEach(1...max(q.choix.count, 1), id: \.self) { Text("\($0)").tag($0) }
                }
                .disabled(!actif)
            }
        default:
            TextField("Votre réponse", text: Binding(get: { ExercicesRegles.texteSaisi(elements) }, set: { t in
                change(ExercicesRegles.elementsTexte(String(t.prefix(500))), false)
            }), axis: .vertical)
            .disabled(!actif)
        }
    }
}
#endif
