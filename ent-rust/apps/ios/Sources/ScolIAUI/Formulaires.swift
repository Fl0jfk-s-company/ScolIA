#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Formulaires publiés à remplir (socle 18), miroir de `Formulaires.kt` : la famille répond pour son enfant, l'élève pour
/// lui-même ; le serveur calcule le répondant et valide tout. Les grilles, classements et autorisations (accords) se
/// terminent sur le web (D-003). Aucune lecture ni réponse ne passe par le cache hors ligne (vie privée).
struct EcranFormulaires: View {
    let modele: AppModele
    @State private var rechargement = 0

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "formulaires#\(rechargement)", charger: {
                // Prénoms des enfants : meilleur effort (un élève n'a pas de famille, un échec ne bloque pas la liste).
                var prenoms: [String: String] = [:]
                if let enfants = try? await modele.client!.mesEnfants() { for e in enfants { prenoms[e.id] = e.prenom } }
                return direct((try await modele.client!.formulairesARepondre(), prenoms))
            }) { (donnees, _) in
                if donnees.0.isEmpty { Text("Aucun formulaire à remplir.") }
                ForEach(donnees.0) { a in
                    NavigationLink {
                        RemplirFormulaire(modele: modele, a: a) { rechargement += 1 }
                    } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(a.titre).font(Academie.police(.headline))
                            if let p = donnees.1[a.eleveId] { Text("Pour \(p)") }
                            if let e = Formulaires.libelleEcheance(a.echeance) { Text(e) }
                            Text(Formulaires.libelleEtat(a)).font(Academie.police(.subheadline)).foregroundStyle(.secondary)
                        }
                        .accessibilityElement(children: .combine)
                    }
                }
            }
        }
        .navigationTitle("Formulaires")
        .masqueSiCapture()
    }
}

private struct RemplirFormulaire: View {
    let modele: AppModele
    let a: ARepondre
    let fini: () -> Void
    @State private var saisies: [String: FrmSaisie] = [:]
    @State private var tente = false
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var recu: FrmRecu?

    var body: some View {
        Form {
            if let r = recu {
                Section {
                    Text(Formulaires.libelleRecu(r)).font(Academie.police(.headline)).accessibilityAddTraits(.updatesFrequently)
                }
            } else {
                Chargeur(modele: modele, cle: "formulaire-\(a.formulaireId)-\(a.eleveId)", charger: {
                    direct(try await modele.client!.formulairePourRepondre(a.formulaireId, eleveId: a.eleveId))
                }) { st, _ in
                    contenu(st)
                }
            }
        }
        .navigationTitle(a.titre)
        .navigationBarTitleDisplayMode(.inline)
        .masqueSiCapture()
    }

    @ViewBuilder
    private func contenu(_ st: FrmStructure) -> some View {
        let erreurs = Formulaires.erreurs(st, saisies)
        let web = Formulaires.aTerminerSurLeWeb(st, saisies, dejaRepondu: a.dejaRepondu)
        let visibles = Formulaires.visibles(st, saisies)
        ForEach(st.sections) { sec in
            let questions = sec.questions.filter { visibles.contains($0.id) }
            if !questions.isEmpty {
                Section {
                    if let aide = sec.aide { Text(aide).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                    ForEach(questions) { q in
                        VueQuestion(q: q, saisie: Binding(get: { saisies[q.id] ?? FrmSaisie() }, set: { saisies[q.id] = $0 }), erreur: tente ? erreurs[q.id] : nil)
                    }
                } header: { Text(sec.titre) }
            }
        }
        Section {
            if a.anonyme { Text(Formulaires.noticeAnonyme).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
            if !web.isEmpty {
                Text("À terminer sur le web : " + web.map(\.libelle).joined(separator: " ; ") + ". Ouvrez ScolIA sur un ordinateur pour envoyer ce formulaire.")
                    .foregroundStyle(.red)
            }
            if let e = erreur { MessageErreur(texte: e) }
            Button(a.anonyme ? "Envoyer ma participation" : (a.dejaRepondu ? "Remplacer ma réponse" : "Envoyer")) {
                tente = true
                if erreurs.isEmpty && web.isEmpty { confirmer = true }
            }
            .disabled(envoi || !web.isEmpty || (a.anonyme && a.dejaRepondu))
        }
        .confirmationDialog(a.dejaRepondu ? "Remplacer votre réponse ?" : "Envoyer votre réponse ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Envoyer") {
                let corps = Formulaires.corps(eleveId: a.eleveId, st, saisies)
                envoi = true
                erreur = nil
                Task { @MainActor in
                    defer { envoi = false }
                    do {
                        if a.anonyme {
                            recu = try await modele.client!.repondreFormulaireAnonyme(a.formulaireId, Formulaires.corpsAnonyme(corps))
                        } else {
                            recu = try await modele.cles.executer(Formulaires.intention(formulaireId: a.formulaireId, corps)) { k in
                                try await modele.client!.repondreFormulaire(a.formulaireId, corps, cle: k)
                            }
                        }
                        fini()
                    } catch ErreurApi.nonAuthentifie {
                        modele.sessionPerdue()
                    } catch ErreurApi.appliTropAncienne(let m) {
                        modele.miseAJourRequise = m
                    } catch ErreurApi.horsLigne {
                        erreur = Formulaires.messageCoupure
                    } catch {
                        erreur = error.localizedDescription
                    }
                }
            }
        } message: {
            Text("« \(a.titre) » sera transmis à l'établissement.")
        }
    }
}

private struct VueQuestion: View {
    let q: FrmQuestion
    @Binding var saisie: FrmSaisie
    let erreur: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            let titre = q.libelle + (q.obligatoire ? " *" : "")
            if Formulaires.informationSeule(q) {
                Text(q.libelle)
            } else if !Formulaires.priseEnCharge(q) {
                Text(titre)
                Text("À remplir sur le web.").font(Academie.police(.footnote)).foregroundStyle(.secondary)
            } else if q.type == "prise_connaissance" {
                Toggle(titre, isOn: Binding(get: { saisie.confirme }, set: { saisie = FrmSaisie(confirme: $0) }))
            } else if Formulaires.choixUnique(q) || Formulaires.choixMultiple(q) {
                Text(titre)
                ForEach(q.options) { o in
                    let coche = saisie.options.contains(o.id)
                    Button {
                        if Formulaires.choixMultiple(q) {
                            var s = saisie.options
                            if coche { s.remove(o.id) } else { s.insert(o.id) }
                            saisie = FrmSaisie(options: s)
                        } else {
                            saisie = FrmSaisie(options: [o.id])
                        }
                    } label: {
                        HStack {
                            Image(systemName: Formulaires.choixMultiple(q) ? (coche ? "checkmark.square" : "square") : (coche ? "largecircle.fill.circle" : "circle")).accessibilityLabel(coche ? "choisi" : "non choisi")
                            Text(o.libelle)
                        }
                        .frame(minHeight: 44, alignment: .leading)
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(coche ? .isSelected : [])
                }
            } else {
                TextField(titre, text: Binding(get: { saisie.texte }, set: { saisie = FrmSaisie(texte: $0) }), prompt: Text(invite), axis: .vertical)
                    .lineLimit(Formulaires.texteLong(q) ? 3...8 : 1...3)
                    .keyboardType(Formulaires.numerique(q) ? .decimalPad : .default)
            }
            if let aide = q.aide { Text(aide).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
            if let e = erreur { Text(e).font(Academie.police(.footnote)).foregroundStyle(.red) }
        }
    }

    private var invite: String { q.type == "date" ? "jj/mm/aaaa" : q.type == "heure" ? "8:30" : "" }
}
#endif
