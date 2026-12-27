#if os(iOS)
import ScolIACore
import SwiftUI

let ecranReinscription = EcranDeclare(.reinscription) { EcranReinscription(modele: $0.modele) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

private enum Geste: Identifiable {
    case confirmer(DossierReinscription)
    case depart(DossierReinscription)
    var id: String {
        switch self {
        case .confirmer(let d): return "confirmer-\(d.id)"
        case .depart(let d): return "depart-\(d.id)"
        }
    }
}

/// Réinscription (inscriptions, socle 3), miroir de `Reinscription.kt` : le responsable confirme la réinscription de
/// chaque enfant (régime au choix) ou annonce son départ, chaque geste après confirmation. Les pièces, la banque et le
/// mandat se font sur le web.
struct EcranReinscription: View {
    let modele: AppModele
    @State private var version = 0
    @State private var geste: Geste?
    @State private var resultat: String?
    @State private var retour: DossierReinscription?
    @State private var erreurRetour: String?

    var body: some View {
        List {
            if let r = resultat { Section { Text(r).accessibilityIdentifier("reinscription-resultat") } }
            if let e = erreurRetour { Section { MessageErreur(texte: e) } }
            Chargeur(modele: modele, cle: "reinscription-\(version)", charger: { direct(try await modele.client!.reinscriptions()) }) { liste, _ in
                if liste.isEmpty { Section { Text("Aucune réinscription à faire pour le moment.") } }
                ForEach(liste) { d in
                    Section(Reinscription.titre(d)) {
                        Text(Reinscription.detail(d))
                        if let e = Reinscription.echeance(d) { Text(e) }
                        if let f = d.fermeture?.motifPublic, !f.isEmpty { Text(f).font(Academie.police(.footnote)) }
                        if let m = d.decisionMotif, !m.isEmpty { Text("Motif : \(m)").font(Academie.police(.footnote)) }
                        let pieces = Reinscription.piecesAttendues(d)
                        if !pieces.isEmpty {
                            Text("Pièces à déposer sur le site de l'établissement :").font(Academie.police(.footnote))
                            ForEach(pieces, id: \.self) { Text("• \($0)").font(Academie.police(.footnote)) }
                        }
                        if Reinscription.peutConfirmer(d) {
                            Button("Confirmer la réinscription") { geste = .confirmer(d) }
                                .accessibilityIdentifier("reinscription-confirmer-\(d.id)")
                        }
                        if Reinscription.peutAnnoncerDepart(d) {
                            Button("Annoncer un départ", role: .destructive) { geste = .depart(d) }
                                .accessibilityIdentifier("reinscription-depart-\(d.id)")
                        }
                        if Reinscription.peutAnnulerDepart(d) {
                            Button("Finalement, mon enfant reste") { erreurRetour = nil; retour = d }
                                .accessibilityIdentifier("reinscription-retour-\(d.id)")
                        }
                    }
                    .accessibilityIdentifier("reinscription-\(d.id)")
                }
            }
        }
        .navigationTitle("Réinscription")
        .masqueSiCapture()
        .confirmationDialog(
            "Annuler l'annonce de départ ?",
            isPresented: Binding(get: { retour != nil }, set: { if !$0 { retour = nil } }),
            titleVisibility: .visible,
            presenting: retour
        ) { d in
            Button("Annuler l'annonce") { Task { await annulerDepart(d) } }
            Button("Retour", role: .cancel) {}
        } message: { d in
            Text(Reinscription.confirmationRetour(d))
        }
        .sheet(item: $geste) { g in
            FormulaireReinscription(modele: modele, geste: g) { message in
                geste = nil
                if let message { resultat = message; version += 1 }
            }
        }
    }

    @MainActor
    private func annulerDepart(_ d: DossierReinscription) async {
        do {
            try await modele.cles.executer("reinscription-retour:\(d.id)") { (k: String) async throws -> Void in
                try await modele.client!.annulerDepart(d.id, cle: k)
            }
            resultat = Reinscription.resultatRetour(d)
            version += 1
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreurRetour = Reinscription.messageCoupure
        } catch {
            erreurRetour = error.localizedDescription
        }
    }
}

private struct FormulaireReinscription: View {
    let modele: AppModele
    let geste: Geste
    /// Appelée à la fermeture ; reçoit le message de réussite, ou `nil` si on a seulement annulé.
    let fermer: (String?) -> Void
    @State private var regime: String?
    @State private var motif = ""
    @State private var date = ""
    @State private var tente = false
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?

    private var dossier: DossierReinscription {
        switch geste { case .confirmer(let d), .depart(let d): return d }
    }
    private var estConfirmation: Bool { if case .confirmer = geste { return true }; return false }

    var body: some View {
        NavigationStack {
            Form {
                if estConfirmation {
                    Section("Régime pour la prochaine année") {
                        Picker("Régime", selection: $regime) {
                            ForEach(Array(Reinscription.regimes.enumerated()), id: \.offset) { Text($0.element.libelle).tag($0.element.code) }
                        }
                        .pickerStyle(.inline)
                        .labelsHidden()
                        Text(Reinscription.confirmation(dossier, regime: regime)).font(Academie.police(.footnote))
                    }
                } else {
                    Section("Motif du départ") {
                        TextField("Pourquoi ?", text: $motif, axis: .vertical)
                            .lineLimit(3...6)
                            .accessibilityIdentifier("depart-motif")
                        if tente, let e = Reinscription.erreurMotif(motif) { Text(e).font(Academie.police(.footnote)).foregroundStyle(.red) }
                    }
                    Section("Date de départ (facultatif)") {
                        TextField("jj/mm/aaaa", text: $date)
                            .keyboardType(.numbersAndPunctuation)
                            .accessibilityIdentifier("depart-date")
                        if tente, let e = Reinscription.erreurDate(date) { Text(e).font(Academie.police(.footnote)).foregroundStyle(.red) }
                    }
                    Section { Text(Reinscription.confirmationDepart(dossier)).font(Academie.police(.footnote)) }
                }
                if let e = erreur { Section { MessageErreur(texte: e) } }
            }
            .navigationTitle(estConfirmation ? "Confirmer" : "Annoncer un départ")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Annuler") { fermer(nil) }.disabled(envoi) }
                ToolbarItem(placement: .confirmationAction) {
                    Button(estConfirmation ? "Confirmer" : "Annoncer") {
                        tente = true
                        if estConfirmation || Reinscription.corpsDepart(motif: motif, date: date) != nil { confirmer = true }
                    }
                    .disabled(envoi)
                    .accessibilityIdentifier("reinscription-valider")
                }
            }
            .confirmationDialog(estConfirmation ? "Confirmer la réinscription ?" : "Annoncer ce départ ?", isPresented: $confirmer, titleVisibility: .visible) {
                Button(estConfirmation ? "Confirmer" : "Annoncer") { Task { await envoyer() } }
                Button("Retour", role: .cancel) {}
            } message: {
                Text(estConfirmation ? Reinscription.confirmation(dossier, regime: regime) : Reinscription.confirmationDepart(dossier))
            }
        }
    }

    @MainActor
    private func envoyer() async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            if estConfirmation {
                let id = dossier.id
                let r = try await modele.cles.executer(Reinscription.intentionConfirmer(id, regime: regime)) { (k: String) async throws -> DossierReinscription in
                    try await modele.client!.confirmerReinscription(id, regime: regime, cle: k)
                }
                fermer(Reinscription.resultatConfirme(r))
            } else {
                guard let corps = Reinscription.corpsDepart(motif: motif, date: date) else { return }
                let id = dossier.id
                let r = try await modele.cles.executer(Reinscription.intentionDepart(corps, id: id)) { (k: String) async throws -> DossierReinscription in
                    try await modele.client!.annoncerDepart(id, corps, cle: k)
                }
                fermer(Reinscription.resultatDepart(r))
            }
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = Reinscription.messageCoupure
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
