#if os(iOS)
import ScolIACore
import SwiftUI

let ecranAbsencesEquipe = EcranDeclare(.absencesEquipe) { EcranAbsencesEquipe(modele: $0.modele) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// 403 : pas de droit de lecture, la section est simplement absente (le serveur filtre et décide).
private func ouvertSinon<T>(_ lire: () async throws -> T) async throws -> T? {
    do { return try await lire() } catch ErreurApi.interdit { return nil }
}

/// Décision du valideur, en attente de sa confirmation.
private enum Decision: Identifiable {
    case valider(AbsencePersonnel), refuser(AbsencePersonnel)
    var absence: AbsencePersonnel {
        switch self {
        case .valider(let a), .refuser(let a): return a
        }
    }
    var id: String {
        switch self {
        case .valider(let a): return "valider-\(a.id)"
        case .refuser(let a): return "refuser-\(a.id)"
        }
    }
}

/// Absences de l'équipe (socle 15, lot A12), miroir de `AbsencesEquipe.kt` : la direction, les valideurs et la vie scolaire
/// voient qui est absent un jour donné (sans nature ni motif : R-AP3) et le valideur décide (valider, refuser) depuis son
/// téléphone. Requalifier, instruire, pièces justificatives, remplacement et compteurs restent sur le web (D-003).
struct EcranAbsencesEquipe: View {
    let modele: AppModele
    @State private var jour = AbsencesPersonnel.aujourdhui()
    @State private var rechargement = 0
    @State private var decision: Decision?
    @State private var note = ""
    @State private var envoi = false
    @State private var erreur: String?

    private var erreurNote: String? { AbsencesPersonnel.erreurNote(note) }

    var body: some View {
        List {
            Section {
                HStack {
                    Button("Veille") { if let j = AbsencesPersonnel.jourDecale(jour, -1) { jour = j } }
                    Spacer()
                    Button("Aujourd'hui") { jour = AbsencesPersonnel.aujourdhui() }
                    Spacer()
                    Button("Lendemain") { if let j = AbsencesPersonnel.jourDecale(jour, 1) { jour = j } }
                }
                .buttonStyle(.bordered)
                Text(AbsencesPersonnel.jourLisible(jour)).font(Academie.police(.headline)).accessibilityAddTraits(.isHeader)
            }
            Chargeur(modele: modele, cle: "equipe-\(jour)", charger: { direct(try await ouvertSinon { try await modele.client!.absencesEquipe(du: jour, au: jour) }) }) { liste, _ in
                if let liste {
                    Section("Qui est absent") {
                        if liste.isEmpty { Text("Personne n'est signalé absent ce jour-là.") }
                        ForEach(liste) { a in Text(AbsencesPersonnel.ligneEquipe(a)).frame(minHeight: 44) }
                    }
                }
            }
            Chargeur(modele: modele, cle: "a-valider#\(rechargement)", charger: { direct(try await ouvertSinon { try await modele.client!.absencesAValider() }) }) { file, _ in
                if let file {
                    Section("À valider") {
                        if let e = erreur { MessageErreur(texte: e) }
                        if file.isEmpty { Text("Aucune absence en attente de décision.") }
                        ForEach(file) { a in carte(a) }
                    }
                }
            }
        }
        .confirmationDialog("Valider cette absence ?", isPresented: Binding(get: { validerEnCours != nil }, set: { if !$0 { decision = nil } }), titleVisibility: .visible) {
            if let a = validerEnCours { Button("Valider") { Task { await decider(.valider(a)) } } }
        } message: {
            if let a = validerEnCours { Text(messageDecision(.valider(a))) }
        }
        .alert("Refuser cette absence ?", isPresented: Binding(get: { refuserEnCours != nil }, set: { if !$0 { decision = nil } })) {
            TextField("Note pour les instructeurs (facultatif)", text: $note)
            if let a = refuserEnCours { Button("Refuser", role: .destructive) { Task { await decider(.refuser(a)) } } }
            Button("Fermer", role: .cancel) { decision = nil }
        } message: {
            if let a = refuserEnCours { Text(erreurNote ?? messageDecision(.refuser(a))) }
        }
        .navigationTitle("Absences de l'équipe")
    }

    private var validerEnCours: AbsencePersonnel? {
        if case .valider(let a)? = decision { return a }
        return nil
    }

    private var refuserEnCours: AbsencePersonnel? {
        if case .refuser(let a)? = decision { return a }
        return nil
    }

    private func messageDecision(_ d: Decision) -> String {
        let qui = "\(d.absence.agentLabel ?? "Un agent") · \(AbsencesPersonnel.periode(d.absence))"
        switch d {
        case .valider: return "\(qui). L'agent et ceux qui organisent la journée en sont informés."
        case .refuser: return "\(qui). L'agent en est informé. Le refus est impossible pour certaines natures : le serveur vous le dira."
        }
    }

    @ViewBuilder
    private func carte(_ a: AbsencePersonnel) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(a.agentLabel ?? "Un agent").font(Academie.police(.headline))
            Text(AbsencesPersonnel.periode(a))
            Text([a.natureLibelle, AbsencesPersonnel.libelleEtat(a.etat)].compactMap { $0 }.joined(separator: " · "))
                .font(Academie.police(.footnote)).foregroundStyle(.secondary)
            if a.decision == "externe" {
                Text("L'employeur décide : l'établissement prend en compte.").font(Academie.police(.footnote)).foregroundStyle(.secondary)
            }
        }
        .accessibilityElement(children: .combine)
        if AbsencesPersonnel.peutDecider(a) {
            HStack {
                Button("Valider") { erreur = nil; decision = .valider(a) }.buttonStyle(.bordered)
                if a.decision != "externe" {
                    Button("Refuser") { erreur = nil; note = ""; decision = .refuser(a) }.buttonStyle(.bordered)
                }
            }
        }
    }

    @MainActor
    private func decider(_ d: Decision) async {
        if case .refuser = d, erreurNote != nil { return }
        envoi = true
        defer { envoi = false }
        let id = d.absence.id
        do {
            switch d {
            case .valider:
                _ = try await modele.cles.executer(AbsencesPersonnel.intentionDecision("valider", id)) { k in try await modele.client!.validerAbsence(id, cle: k) }
            case .refuser:
                let n = AbsencesPersonnel.noteOuNil(note)
                _ = try await modele.cles.executer(AbsencesPersonnel.intentionDecision("refuser", id, n)) { k in try await modele.client!.refuserAbsence(id, note: n, cle: k) }
            }
            decision = nil
            note = ""
            rechargement += 1
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = "La connexion a échoué : la décision n'est peut-être pas partie. Rouvrez la liste avant de recommencer."
            decision = nil
        } catch {
            erreur = error.localizedDescription
            decision = nil
        }
    }
}
#endif
