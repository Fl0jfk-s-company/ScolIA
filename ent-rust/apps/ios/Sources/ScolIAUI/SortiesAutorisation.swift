#if os(iOS)
import ScolIACore
import SwiftUI

let ecranSortiesAutorisation = EcranDeclare(.sortiesAutorisation) { EcranSortiesAutorisation(modele: $0.modele) }

// « Sorties : autorisations » (socle 42, famille), miroir d'`SortiesAutorisation.kt` : lire l'invitation d'une sortie pour son
// enfant, voir le détail, accepter ou refuser, ou signaler son désaccord avec l'autre responsable. Le serveur juge tout
// (titulaire, campagne, une seule décision) et ne révèle jamais la position de l'autre responsable. Rien en cache hors ligne.

struct EcranSortiesAutorisation: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "sorties-autorisations", charger: {
                Lecture(valeur: SortiesAutorisation.ordonner(try await modele.client!.engagementsSorties()), horsLigne: false, horodatage: Date())
            }) { l, recharger in
                if l.isEmpty { Text(SortiesAutorisation.aucune) }
                ForEach(l) { CarteAutorisation(modele: modele, e: $0, recharger: recharger) }
            }
            Section { Text(SortiesAutorisation.mentionWeb).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
        }
        .navigationTitle("Autorisations de sortie")
        .masqueSiCapture()
    }
}

private enum Geste: Identifiable {
    case accepter, refuser, opposer
    var id: Int { switch self { case .accepter: return 0; case .refuser: return 1; case .opposer: return 2 } }
}

private struct CarteAutorisation: View {
    let modele: AppModele
    let e: EngagementSortie
    let recharger: () -> Void
    @State private var geste: Geste?
    @State private var envoi = false
    @State private var opposee = false
    @State private var message: String?
    @State private var erreur: String?
    @State private var detail: [String]?
    @State private var detailErreur = false

    var body: some View {
        Section(SortiesAutorisation.titre(e)) {
            Text(SortiesAutorisation.libelleDecision(e)).font(Academie.police(.headline))
            ForEach(SortiesAutorisation.lignes(e), id: \.self) { Text($0) }
            Button("Voir le détail de la sortie") { Task { await voirDetail() } }.disabled(envoi || detail != nil)
            if let d = detail {
                ForEach(Array(d.enumerated()), id: \.offset) { _, l in Text(l).font(Academie.police(.subheadline)) }
            } else if detailErreur {
                Text(SortiesAutorisation.detailIndisponible)
            }
            if let x = erreur { MessageErreur(texte: x) }
            if let m = message { Text(m) }
            if SortiesAutorisation.aSigner(e) && !opposee {
                Button("J'accepte") { geste = .accepter }.buttonStyle(.borderedProminent).disabled(envoi)
                Button("Je refuse") { geste = .refuser }.disabled(envoi)
                Button("Je m'oppose à cette sortie", role: .destructive) { geste = .opposer }.disabled(envoi)
            }
        }
        .confirmationDialog(titreDialogue, isPresented: Binding(get: { geste != nil }, set: { if !$0 { geste = nil } }), titleVisibility: .visible) {
            Button(geste == .opposer ? "Confirmer mon opposition" : "Confirmer", role: geste == .opposer ? .destructive : nil) {
                if let g = geste { Task { await agir(g) } }
            }
        } message: {
            Text(texteDialogue)
        }
    }

    private var titreDialogue: String {
        switch geste {
        case .opposer: return "S'opposer à la sortie ?"
        case .accepter: return "Accepter la sortie ?"
        default: return "Refuser la sortie ?"
        }
    }

    private var texteDialogue: String {
        switch geste {
        case .opposer: return "\(e.enfantPrenom) : \(SortiesAutorisation.noteOpposition)"
        case .accepter: return SortiesAutorisation.questionSignature(e, decision: SortiesAutorisation.accepter)
        default: return SortiesAutorisation.questionSignature(e, decision: SortiesAutorisation.refuser)
        }
    }

    @MainActor
    private func voirDetail() async {
        do {
            // L'ouverture de l'invitation est tracée par le serveur ; le détail est celui de « Sorties et voyages ».
            _ = try await modele.client!.lireEngagementSortie(e)
            detail = Sorties.lignesDetail(try await modele.client!.detailSortieFamille(e.sortieId))
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            detailErreur = true
        }
    }

    @MainActor
    private func agir(_ g: Geste) async {
        envoi = true
        erreur = nil
        message = nil
        defer { envoi = false; geste = nil }
        do {
            switch g {
            case .opposer:
                try await modele.cles.executer(SortiesAutorisation.intention("opposer", e)) { (k: String) async throws -> Void in
                    try await modele.client!.opposerEngagementSortie(e, cle: k)
                }
                message = SortiesAutorisation.oppose
                opposee = true
            case .accepter, .refuser:
                let decision = g == .accepter ? SortiesAutorisation.accepter : SortiesAutorisation.refuser
                _ = try await modele.cles.executer(SortiesAutorisation.intention(decision, e)) { (k: String) async throws -> EtatEngagement in
                    try await modele.client!.signerEngagementSortie(e, decision: decision, cle: k)
                }
                message = SortiesAutorisation.messageSucces(decision)
            }
            recharger()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = g == .opposer ? SortiesAutorisation.echecOpposition : error.localizedDescription
            // Le prix ou la campagne a pu changer : la carte se relit, le message dit pourquoi.
            if g != .opposer { recharger() }
        }
    }
}
#endif
