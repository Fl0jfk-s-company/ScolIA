#if os(iOS)
import ScolIACore
import SwiftUI

let ecranConseilsClasse = EcranDeclare(.conseilsClasse) { EcranConseilsClasse(modele: $0.modele) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

private func jourParis() -> String {
    var cal = Calendar(identifier: .gregorian)
    cal.timeZone = TimeZone(identifier: "Europe/Paris") ?? .current
    let p = cal.dateComponents([.year, .month, .day], from: Date())
    return String(format: "%04d-%02d-%02d", p.year ?? 1970, p.month ?? 1, p.day ?? 1)
}

/// Conseils de classe (socle 21, EVA-08 et EVA-09), miroir de `ConseilsClasse.kt` : les conseils que le personnel peut préparer,
/// le tableau de préparation (moyennes, appréciations manquantes, vie scolaire quand l'acteur la suit) et, pour la direction ou
/// le professeur principal, la décision du conseil pour chaque élève et l'avis sur les vœux. Le serveur décide de tout. L'appli ne
/// propose ni ne remplit rien : chaque enregistrement est un geste explicite.
struct EcranConseilsClasse: View {
    let modele: AppModele
    @State private var ouvert: String?

    var body: some View {
        if let id = ouvert {
            PreparationVue(modele: modele, id: id) { ouvert = nil }
        } else {
            ListeConseils(modele: modele) { ouvert = $0 }
        }
    }
}

private struct ListeConseils: View {
    let modele: AppModele
    let ouvrir: (String) -> Void

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "conseils-liste", charger: { direct(try await modele.client!.conseilsClasse()) }) { l, _ in
                let tries = ConseilClasse.conseilsTries(l, aujourdhui: jourParis())
                Section("Conseils de classe") {
                    if tries.isEmpty { Text("Aucun conseil à préparer pour le moment.") }
                    ForEach(tries) { c in
                        VStack(alignment: .leading, spacing: 6) {
                            Ligne(titre: ConseilClasse.libelleConseil(c), detail: ConseilClasse.detailConseil(c), droite: ConseilClasse.libelleStatut(c.statut))
                            Button("Préparer ce conseil") { ouvrir(c.id) }
                                .frame(minHeight: 44)
                                .accessibilityIdentifier("conseil-ouvrir-\(c.id)")
                        }
                    }
                }
            }
            Text("La planification des conseils et l'arrêt des périodes se font sur le web.").font(Academie.police(.footnote))
        }
        .navigationTitle("Conseils de classe")
    }
}

private struct PreparationVue: View {
    let modele: AppModele
    let id: String
    let retour: () -> Void
    @State private var version = 0
    @State private var message: String?

    var body: some View {
        List {
            Button("Retour aux conseils", action: retour)
                .frame(minHeight: 44)
                .accessibilityIdentifier("conseil-retour")
            if let message { Text(message).accessibilityIdentifier("conseil-message") }
            Chargeur(modele: modele, cle: "conseil-\(id)-\(version)", charger: { direct(try await modele.client!.preparationConseil(id)) }) { p, _ in
                Section(ConseilClasse.libelleConseil(p.conseil)) {
                    Text(ConseilClasse.detailConseil(p.conseil))
                    Text("Moyenne de la classe : \(ConseilClasse.libelleMoyenne(p.moyenneClasse))")
                    Text(ConseilClasse.progression(p)).accessibilityIdentifier("conseil-progression")
                    ForEach(ConseilClasse.alertes(p), id: \.self) { Text($0).foregroundStyle(.red) }
                    if !p.peutDecider {
                        Text("Lecture seule : seuls la direction et le professeur principal enregistrent les décisions.").font(Academie.police(.footnote))
                    }
                }
                ForEach(p.eleves) { e in
                    EleveVue(modele: modele, conseil: p.conseil, peutDecider: p.peutDecider, e: e) { retourMessage in
                        message = retourMessage ?? "Enregistré."
                        version += 1
                    }
                }
            }
        }
        .navigationTitle("Préparation")
    }
}

private struct EleveVue: View {
    let modele: AppModele
    let conseil: ConseilClasseVue
    let peutDecider: Bool
    let e: EleveConseil
    let termine: (String?) -> Void
    @State private var decider = false
    @State private var voeu: VoeuAvisVue?

    var body: some View {
        Section {
            VStack(alignment: .leading, spacing: 4) {
                Text(ConseilClasse.nomEleve(e)).font(Academie.police(.headline))
                Text(ConseilClasse.libelleMoyenne(e.moyenneGenerale))
                if let v = ConseilClasse.libelleVieScolaire(e) { Text(v).font(Academie.police(.subheadline)) }
                if !e.appreciationsManquantes.isEmpty {
                    Text("Appréciation manquante : \(e.appreciationsManquantes.joined(separator: ", "))").foregroundStyle(.red)
                }
                if let g = e.appreciationGenerale, !g.isEmpty { Text("Appréciation générale : \(g)").font(Academie.police(.subheadline)) }
                if let d = ConseilClasse.libelleDecisionPrise(e.decision) {
                    Text("Décision : \(d)").accessibilityIdentifier("conseil-decision-\(e.eleveId)")
                }
                if let a = e.decision?.appreciation, !a.isEmpty { Text("Conseil : \(a)").font(Academie.police(.subheadline)) }
            }
            .sheet(isPresented: $decider) {
                DecisionVue(modele: modele, conseil: conseil, e: e) { ok in decider = false; if ok { termine(nil) } }
            }
            .sheet(item: $voeu) { v in
                AvisVue(modele: modele, conseil: conseil, v: v) { ok in voeu = nil; if ok { termine(nil) } }
            }
            ForEach(e.voeux) { v in
                Text("Vœu \(v.rang) : \(v.filiereLibelle) · avis \(ConseilClasse.libelleAvis(v.avis) ?? "non donné")").font(Academie.police(.subheadline))
                if ConseilClasse.peutDonnerAvis(conseil, peutDecider: peutDecider) {
                    Button("Donner l'avis du conseil") { voeu = v }
                        .frame(minHeight: 44)
                        .accessibilityIdentifier("conseil-avis-\(v.voeuId)")
                }
            }
            if ConseilClasse.peutSaisirDecision(conseil, peutDecider: peutDecider, e) {
                Button(e.decision == nil ? "Enregistrer la décision" : "Modifier la décision") { decider = true }
                    .frame(minHeight: 44)
                    .accessibilityIdentifier("conseil-decider-\(e.eleveId)")
            }
        }
    }
}

private struct DecisionVue: View {
    let modele: AppModele
    let conseil: ConseilClasseVue
    let e: EleveConseil
    /// `true` si la décision est enregistrée, `false` si on annule.
    let fin: (Bool) -> Void
    @State private var appreciation: String
    @State private var mention: String?
    @State private var decision: String?
    @State private var avisOrientation: String
    @State private var envoi = false
    @State private var erreur: String?

    init(modele: AppModele, conseil: ConseilClasseVue, e: EleveConseil, fin: @escaping (Bool) -> Void) {
        self.modele = modele; self.conseil = conseil; self.e = e; self.fin = fin
        _appreciation = State(initialValue: e.decision?.appreciation ?? "")
        _mention = State(initialValue: e.decision?.mention.flatMap { $0 == "aucune" ? nil : $0 })
        _decision = State(initialValue: e.decision?.decisionCode.flatMap { $0 == "aucune" ? nil : $0 })
        _avisOrientation = State(initialValue: e.decision?.avisOrientation ?? "")
    }

    private var corps: DecisionConseilCorps? {
        ConseilClasse.corpsDecision(eleveId: e.eleveId, appreciation: appreciation, mention: mention, decision: decision, avisOrientation: avisOrientation)
    }

    var body: some View {
        NavigationStack {
            Form {
                if let erreur { Text(erreur).foregroundStyle(.red) }
                Section("Appréciation du conseil") {
                    TextField("Appréciation", text: $appreciation, axis: .vertical)
                        .lineLimit(3...8)
                        .accessibilityIdentifier("conseil-appreciation")
                    Text("\(appreciation.count) / \(ConseilClasse.appreciationMax)").font(Academie.police(.footnote))
                }
                Section("Mention") {
                    Picker("Mention", selection: $mention) {
                        Text("Aucune").tag(String?.none)
                        ForEach(ConseilClasse.mentions, id: \.code) { m in Text(m.libelle).tag(String?.some(m.code)) }
                    }
                }
                Section("Décision") {
                    Picker("Décision", selection: $decision) {
                        Text("Aucune").tag(String?.none)
                        ForEach(ConseilClasse.decisions, id: \.code) { d in Text(d.libelle).tag(String?.some(d.code)) }
                    }
                }
                Section("Avis d'orientation (facultatif)") {
                    TextField("Avis d'orientation", text: $avisOrientation, axis: .vertical)
                        .accessibilityIdentifier("conseil-orientation")
                }
                Section { Text("Rien n'est coché d'avance : chaque choix est celui du conseil.").font(Academie.police(.footnote)) }
            }
            .navigationTitle("Décision : \(ConseilClasse.nomEleve(e))")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Annuler") { fin(false) }.disabled(envoi) }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Enregistrer") { Task { await envoyer() } }
                        .disabled(corps == nil || envoi)
                        .accessibilityIdentifier("conseil-enregistrer")
                }
            }
        }
    }

    private func envoyer() async {
        guard let corps else { return }
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            _ = try await modele.cles.executer(ConseilClasse.intentionDecision(conseil.id, e.eleveId)) { k in try await modele.client!.deciderConseil(conseil.id, corps, cle: k) }
            fin(true)
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch is CancellationError {
            return
        } catch {
            erreur = error.localizedDescription
        }
    }
}

private struct AvisVue: View {
    let modele: AppModele
    let conseil: ConseilClasseVue
    let v: VoeuAvisVue
    let fin: (Bool) -> Void
    @State private var avis: String?
    @State private var motivation: String
    @State private var envoi = false
    @State private var erreur: String?

    init(modele: AppModele, conseil: ConseilClasseVue, v: VoeuAvisVue, fin: @escaping (Bool) -> Void) {
        self.modele = modele; self.conseil = conseil; self.v = v; self.fin = fin
        _avis = State(initialValue: v.avis)
        _motivation = State(initialValue: v.motivation)
    }

    private var corps: AvisVoeuCorps? { ConseilClasse.corpsAvisVoeu(voeuId: v.voeuId, avis: avis, motivation: motivation) }

    var body: some View {
        NavigationStack {
            Form {
                if let erreur { Text(erreur).foregroundStyle(.red) }
                Section("Avis du conseil") {
                    Picker("Avis", selection: $avis) {
                        Text("À choisir").tag(String?.none)
                        ForEach(ConseilClasse.avis, id: \.code) { a in Text(a.libelle).tag(String?.some(a.code)) }
                    }
                    .pickerStyle(.segmented)
                }
                Section("Motivation") {
                    TextField("Motivation", text: $motivation, axis: .vertical)
                        .accessibilityIdentifier("conseil-motivation")
                }
            }
            .navigationTitle("Vœu \(v.rang) : \(v.filiereLibelle)")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Annuler") { fin(false) }.disabled(envoi) }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Enregistrer l'avis") { Task { await envoyer() } }
                        .disabled(corps == nil || envoi)
                        .accessibilityIdentifier("conseil-avis-enregistrer")
                }
            }
        }
    }

    private func envoyer() async {
        guard let corps else { return }
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            _ = try await modele.cles.executer(ConseilClasse.intentionAvis(conseil.id, v.voeuId)) { k in try await modele.client!.avisVoeuConseil(conseil.id, corps, cle: k) }
            fin(true)
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch is CancellationError {
            return
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
