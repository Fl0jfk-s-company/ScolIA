#if os(iOS)
import ScolIACore
import SwiftUI

let ecranDemandesEdt = EcranDeclare(.demandesEdt) { EcranDemandesEdt(modele: $0.modele, me: $0.me, enseigne: $0.espace.enseigne) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

private func ouvertSinon<T>(_ vide: T, _ lire: () async throws -> T) async throws -> T {
    do { return try await lire() } catch ErreurApi.interdit { return vide } catch ErreurApi.introuvable { return vide }
}

// Demandes d'emploi du temps des professeurs (socle 10, T13), miroir de `DemandesEdt.kt` (Android). Professeur : suivre ses demandes,
// retirer celle qui n'est pas décidée, répondre à l'échange qu'un collègue propose. Adjoint : accepter ou refuser (motif obligatoire) la
// file. Le serveur refait tous les contrôles à l'acceptation et dit si la modification est appliquée.

private struct DemandesLues {
    let file: [DemandeEdt]
    let mes: [DemandeEdt]
}

struct EcranDemandesEdt: View {
    let modele: AppModele
    let me: Me
    /// Le personnel qui enseigne peut déposer une demande (affichage seulement, le serveur juge).
    let enseigne: Bool
    @State private var message: String?
    @State private var blocage: [String] = []
    @State private var aRefuser: DemandeEdt?
    @State private var motif = ""
    @State private var tente = false
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        List {
            if let m = message { Section { Text(m).font(Academie.police(.headline)) } }
            if !blocage.isEmpty { Section { ForEach(blocage, id: \.self) { Text($0).foregroundStyle(.red) } } }
            Chargeur(modele: modele, cle: "demandes-edt", charger: {
                let file = try await ouvertSinon([DemandeEdt]()) { try await modele.client!.fileDemandesEdt() }
                let mes = try await ouvertSinon([DemandeEdt]()) { try await modele.client!.mesDemandesEdt() }
                return direct(DemandesLues(file: file, mes: DemandesEdt.trier(mes, moi: me.userId)))
            }) { lues, recharger in
                if !lues.file.isEmpty {
                    // La feuille de refus est posée sur cette seule section (pas sur un groupe de sections).
                    Section("À traiter") {
                        if let e = erreur, aRefuser == nil { MessageErreur(texte: e) }
                        ForEach(lues.file) { d in
                            VStack(alignment: .leading, spacing: 6) {
                                CorpsDemande(d: d)
                                Button("Accepter") { Task { await decider(d, accepte: true, motif: nil, recharger) } }
                                    .buttonStyle(.borderless).disabled(envoi)
                                    .accessibilityIdentifier("edt-accepter-\(d.id)")
                                Button("Refuser", role: .destructive) { motif = ""; tente = false; erreur = nil; aRefuser = d }
                                    .buttonStyle(.borderless).disabled(envoi)
                                    .accessibilityIdentifier("edt-refuser-\(d.id)")
                            }
                        }
                    }
                    .sheet(item: $aRefuser) { d in
                        NavigationStack {
                            Form {
                                Section(DemandesEdt.resume(d)) {
                                    ForEach(d.precisions, id: \.self) { Text($0).font(Academie.police(.footnote)) }
                                    TextField("Motif du refus", text: $motif, axis: .vertical).lineLimit(2...6)
                                        .onChange(of: motif) { _, v in if v.count > DemandesEdt.motifMax { motif = String(v.prefix(DemandesEdt.motifMax)) } }
                                    if tente, let e = DemandesEdt.motifRefus(motif).erreur { Text(e).foregroundStyle(.red) }
                                    if let e = erreur { MessageErreur(texte: e) }
                                }
                            }
                            .navigationTitle("Refuser cette demande")
                            .interactiveDismissDisabled(envoi)
                            .toolbar {
                                ToolbarItem(placement: .cancellationAction) { Button("Retour") { aRefuser = nil }.disabled(envoi) }
                                ToolbarItem(placement: .confirmationAction) {
                                    Button("Refuser") {
                                        tente = true
                                        if let m = DemandesEdt.motifRefus(motif).motif { Task { await decider(d, accepte: false, motif: m, recharger) } }
                                    }
                                    .disabled(envoi)
                                }
                            }
                        }
                    }
                }
                Section("Mes demandes") {
                    if lues.mes.isEmpty { Text(DemandesEdt.aucune) }
                    ForEach(lues.mes) { d in
                        VStack(alignment: .leading, spacing: 6) {
                            CorpsDemande(d: d)
                            if DemandesEdt.peutRepondre(d, moi: me.userId) {
                                Button("Accepter l'échange") { Task { await echange(d, true, recharger) } }
                                    .buttonStyle(.borderless).disabled(envoi)
                                Button("Refuser l'échange") { Task { await echange(d, false, recharger) } }
                                    .buttonStyle(.borderless).disabled(envoi)
                            }
                            if DemandesEdt.peutAnnuler(d, moi: me.userId) {
                                Button("Retirer ma demande", role: .destructive) { Task { await retirer(d, recharger) } }
                                    .buttonStyle(.borderless).disabled(envoi)
                            }
                        }
                    }
                }
                Section {
                    if let e = erreur, aRefuser == nil { MessageErreur(texte: e) }
                    if enseigne {
                        NavigationLink("Demander un changement sur un de mes cours") {
                            DepotDemandeEdt(modele: modele, moi: me.userId) { m in message = m; recharger() }
                        }
                        .accessibilityIdentifier("edt-nouvelle")
                    }
                }
            }
        }
        .navigationTitle("Demandes d'emploi du temps")
        .masqueSiCapture()
    }

    @MainActor
    private func decider(_ d: DemandeEdt, accepte: Bool, motif m: String?, _ recharger: () -> Void) async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            let r = try await modele.cles.executer(DemandesEdt.intentionDecision(d.id, accepte: accepte, motif: m), famille: DemandesEdt.familleIntention) { (k: String) async throws -> ResultatDemandeEdt in
                try await modele.client!.deciderDemandeEdt(d.id, accepte: accepte, motif: m, cle: k)
            }
            message = DemandesEdt.libelleDecision(r)
            blocage = r.appliquee ? [] : r.conflits.map(DemandesEdt.libelleConflit)
            aRefuser = nil
            motif = ""
            recharger()
        } catch ErreurApi.nonAuthentifie {
            aRefuser = nil
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            aRefuser = nil
            modele.miseAJourRequise = m
        } catch ErreurApi.interdit {
            erreur = DemandesEdt.refus
        } catch {
            erreur = error.localizedDescription
        }
    }

    @MainActor
    private func echange(_ d: DemandeEdt, _ accepte: Bool, _ recharger: () -> Void) async {
        await agir(DemandesEdt.reponseEnvoyee, recharger) {
            _ = try await modele.cles.executer(DemandesEdt.intentionEchange(d.id, accepte: accepte), famille: DemandesEdt.familleIntention) { (k: String) async throws -> DemandeEdt in
                try await modele.client!.repondreEchangeEdt(d.id, accepte: accepte, cle: k)
            }
        }
    }

    @MainActor
    private func retirer(_ d: DemandeEdt, _ recharger: () -> Void) async {
        await agir(DemandesEdt.retiree, recharger) {
            _ = try await modele.cles.executer(DemandesEdt.intentionAnnuler(d.id), famille: DemandesEdt.familleIntention) { (k: String) async throws -> DemandeEdt in
                try await modele.client!.annulerDemandeEdt(d.id, cle: k)
            }
        }
    }

    @MainActor
    private func agir(_ succes: String, _ recharger: () -> Void, _ action: () async throws -> Void) async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            try await action()
            message = succes
            blocage = []
            recharger()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.interdit {
            erreur = DemandesEdt.refus
        } catch {
            erreur = error.localizedDescription
        }
    }
}

private struct CorpsDemande: View {
    let d: DemandeEdt
    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(DemandesEdt.resume(d)).font(Academie.police(.headline))
            ForEach(d.precisions, id: \.self) { Text($0).font(Academie.police(.subheadline)) }
            Text(DemandesEdt.libelleEtat(d.etat))
            if let r = d.raison, !r.isEmpty { Text("Raison : \(r)").font(Academie.police(.footnote)).foregroundStyle(.secondary) }
            if let m = d.decisionMotif, !m.isEmpty { Text("Motif de la décision : \(m)").font(Academie.police(.footnote)).foregroundStyle(.secondary) }
        }
        .accessibilityElement(children: .combine)
    }
}

#endif
