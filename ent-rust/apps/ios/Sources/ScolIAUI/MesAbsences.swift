#if os(iOS)
import ScolIACore
import SwiftUI

let ecranMesAbsences = EcranDeclare(.mesAbsences) { EcranMesAbsences(modele: $0.modele) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Geste de l'agent sur l'une de ses absences, en attente de sa confirmation.
private enum Geste: Identifiable {
    case annuler(AbsencePersonnel), prolonger(AbsencePersonnel), ecourter(AbsencePersonnel), confirmer(AbsencePersonnel)
    var absence: AbsencePersonnel {
        switch self {
        case .annuler(let a), .prolonger(let a), .ecourter(let a), .confirmer(let a): return a
        }
    }
    var id: String {
        switch self {
        case .annuler(let a): return "annuler-\(a.id)"
        case .prolonger(let a): return "prolonger-\(a.id)"
        case .ecourter(let a): return "ecourter-\(a.id)"
        case .confirmer(let a): return "confirmer-\(a.id)"
        }
    }
    var titre: String {
        switch self {
        case .annuler: return "Annuler cette absence ?"
        case .prolonger: return "Prolonger l'absence"
        case .ecourter: return "Reprendre plus tôt"
        case .confirmer: return "Confirmer cette absence ?"
        }
    }
}

/// Mes absences (absences du personnel, socle 15, lot A12), miroir de `MesAbsences.kt` : tout agent déclare la sienne en
/// trente secondes depuis son téléphone, puis la suit (validée ? refusée ?), la prolonge, reprend plus tôt ou l'annule.
/// Valider, requalifier, les pièces justificatives, le remplacement et les compteurs restent sur le web (D-003). Le
/// serveur décide de tout ; le texte libre n'est proposé que si la nature le permet.
struct EcranMesAbsences: View {
    let modele: AppModele
    @State private var debut = ""
    @State private var fin = ""
    @State private var heureDebut = ""
    @State private var heureFin = ""
    @State private var nature: String?
    @State private var texte = ""
    @State private var provisoire = false
    @State private var tente = false
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var recu: DeclarationAbsence?
    @State private var rechargement = 0
    @State private var geste: Geste?
    @State private var dateGeste = ""
    @State private var erreurGeste: String?

    private func saisie() -> AbsencesPersonnel.Saisie {
        .init(debut: debut, fin: fin, heureDebut: heureDebut, heureFin: heureFin, natureCode: nature, texteLibre: texte, finProvisoire: provisoire)
    }

    /// Une écriture : gère session perdue, mise à jour requise, coupure ; `true` si elle a abouti.
    @MainActor
    private func ecrire(_ action: () async throws -> Void, surErreur: (String) -> Void) async -> Bool {
        envoi = true
        defer { envoi = false }
        do {
            try await action()
            rechargement += 1
            return true
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            surErreur(AbsencesPersonnel.messageCoupure)
        } catch {
            surErreur(error.localizedDescription)
        }
        return false
    }

    var body: some View {
        Form {
            SectionSollicitations(modele: modele)
            Chargeur(modele: modele, cle: "absences-natures#\(rechargement)", charger: { direct(try await modele.client!.naturesAbsence()) }) { natures, _ in
                formulaire(natures)
            }
            Section("Mon suivi") {
                Chargeur(modele: modele, cle: "absences-moi#\(rechargement)", charger: { direct(try await modele.client!.mesAbsencesPersonnel()) }) { liste, _ in
                    suivi(liste)
                }
            }
        }
        .confirmationDialog(geste?.titre ?? "", isPresented: Binding(get: { geste != nil && !gesteAvecDate }, set: { if !$0 { geste = nil } }), titleVisibility: .visible) {
            if let g = geste {
                Button(g.titre) { Task { await valider(g) } }
            }
        } message: {
            if let g = geste { Text(texteGeste(g)) }
        }
        .alert(geste?.titre ?? "", isPresented: Binding(get: { geste != nil && gesteAvecDate }, set: { if !$0 { geste = nil } })) {
            TextField("JJ/MM/AAAA", text: $dateGeste)
            Button("Valider") { if let g = geste { Task { await valider(g) } } }
            Button("Fermer", role: .cancel) { geste = nil }
        } message: {
            if case .ecourter? = geste, erreurGeste == nil {
                Text("Dernier jour d'absence, au format JJ/MM/AAAA. \(AbsencesPersonnel.avisReprise)")
            } else {
                Text(erreurGeste ?? "Dernier jour d'absence, au format JJ/MM/AAAA.")
            }
        }
        .navigationTitle("Mes absences")
    }

    private var gesteAvecDate: Bool {
        switch geste {
        case .prolonger, .ecourter: return true
        default: return false
        }
    }

    private func texteGeste(_ g: Geste) -> String {
        switch g {
        case .annuler: return "\(AbsencesPersonnel.periode(g.absence)). Rien n'est supprimé : l'absence est marquée annulée et la direction en est informée. Possible seulement avant son début."
        case .confirmer: return "\(AbsencesPersonnel.periode(g.absence)). Un collègue l'a signalée pour vous : confirmez que vous êtes bien absent(e)."
        default: return AbsencesPersonnel.periode(g.absence)
        }
    }

    @ViewBuilder
    private func formulaire(_ natures: [NatureAbsence]) -> some View {
        let erreurSaisie = AbsencesPersonnel.erreur(saisie(), natures: natures)
        let permis = natures.first(where: { $0.code == nature })?.texteLibrePermis == true
        Section {
            Text("Vous serez absent(e) ? Prévenez ici : la direction et les personnes qui organisent la journée sont informées. Votre motif n'est jamais montré à ceux qui organisent les cours.")
                .font(Academie.police(.subheadline))
        }
        if let r = recu {
            Section {
                VStack(alignment: .leading, spacing: 4) {
                    Text("Absence enregistrée").font(Academie.police(.headline))
                    ForEach(r.absences) { a in Text("\(AbsencesPersonnel.periode(a)) · \(AbsencesPersonnel.libelleEtat(a.etat))") }
                    if !r.chevauchements.isEmpty {
                        Text("Attention : cette période en recoupe une autre déjà déclarée. Vérifiez la liste ci-dessous ; rien n'a été bloqué.")
                    }
                }
                .accessibilityElement(children: .combine)
            }
        }
        Section("Motif") {
            Picker("Motif", selection: $nature) {
                Text("Je préciserai plus tard").tag(String?.none)
                ForEach(natures) { n in Text(n.libelle).tag(String?.some(n.code)) }
            }
            .pickerStyle(.inline)
            .labelsHidden()
        }
        Section("Quand") {
            TextField("Premier jour (JJ/MM/AAAA)", text: $debut).keyboardType(.numbersAndPunctuation)
            TextField("Dernier jour (JJ/MM/AAAA)", text: $fin).keyboardType(.numbersAndPunctuation)
            TextField("De (08:30), facultatif", text: $heureDebut).keyboardType(.numbersAndPunctuation)
            TextField("À (12:00), facultatif", text: $heureFin).keyboardType(.numbersAndPunctuation)
            Text("Laissez les heures vides pour des journées entières.").font(Academie.police(.footnote)).foregroundStyle(.secondary)
            Toggle("Je prolongerai peut-être : la fin est une estimation", isOn: $provisoire)
            if permis {
                TextField("Précision (facultatif)", text: $texte, axis: .vertical).lineLimit(2...5)
            }
            if tente, let e = erreurSaisie { MessageErreur(texte: e) }
            if let e = erreur { MessageErreur(texte: e) }
            Button("Déclarer mon absence") {
                tente = true
                if erreurSaisie == nil { confirmer = true }
            }
            .disabled(envoi)
        }
        // Envoi : la direction est informée, confirmation humaine.
        .confirmationDialog("Prévenir l'établissement ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Envoyer") {
                let corps = AbsencesPersonnel.corps(saisie())
                erreur = nil
                recu = nil
                Task { @MainActor in
                    let ok = await ecrire({
                        recu = try await modele.cles.executer(AbsencesPersonnel.intention(corps)) { k in try await modele.client!.declarerAbsence(corps, cle: k) }
                    }, surErreur: { erreur = $0 })
                    if ok {
                        debut = ""; fin = ""; heureDebut = ""; heureFin = ""; nature = nil; texte = ""; provisoire = false; tente = false
                    }
                }
            }
        } message: {
            Text("Votre absence du \(AbsencesPersonnel.net(debut)) au \(AbsencesPersonnel.net(fin)) sera enregistrée et la direction sera informée.")
        }
    }

    @ViewBuilder
    private func suivi(_ liste: [AbsencePersonnel]) -> some View {
        let tri = liste.sorted { $0.debut > $1.debut }
        let avenir = tri.filter { AbsencesPersonnel.estAVenir($0) }
        let passees = tri.filter { !AbsencesPersonnel.estAVenir($0) }
        if liste.isEmpty { Text("Aucune absence déclarée dans cet établissement.") }
        if !avenir.isEmpty {
            Text("En cours et à venir").font(Academie.police(.subheadline).bold())
            ForEach(avenir) { a in carte(a, actions: true) }
        }
        if !passees.isEmpty {
            Text("Passées ou annulées").font(Academie.police(.subheadline).bold())
            ForEach(passees) { a in carte(a, actions: false) }
        }
    }

    @ViewBuilder
    private func carte(_ a: AbsencePersonnel, actions: Bool) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(AbsencesPersonnel.titre(a)).font(Academie.police(.headline))
            Text(AbsencesPersonnel.periode(a))
            Text(AbsencesPersonnel.libelleEtat(a.etat)).font(Academie.police(.footnote)).foregroundStyle(.secondary)
            if a.decision == "externe" {
                Text("Décision de l'employeur ; l'établissement la prend en compte.").font(Academie.police(.footnote)).foregroundStyle(.secondary)
            }
        }
        .accessibilityElement(children: .combine)
        if actions {
            HStack {
                if AbsencesPersonnel.peutConfirmer(a) { Button("Confirmer") { ouvrir(.confirmer(a)) }.buttonStyle(.bordered) }
                if AbsencesPersonnel.peutChangerFin(a) {
                    Button("Prolonger") { ouvrir(.prolonger(a)) }.buttonStyle(.bordered)
                    Button("Reprendre plus tôt") { ouvrir(.ecourter(a)) }.buttonStyle(.bordered)
                }
                if AbsencesPersonnel.peutAnnuler(a) { Button("Annuler") { ouvrir(.annuler(a)) }.buttonStyle(.bordered) }
            }
        }
    }

    private func ouvrir(_ g: Geste) {
        dateGeste = AbsencesPersonnel.dernierJourSaisie(g.absence)
        erreurGeste = nil
        geste = g
    }

    @MainActor
    private func valider(_ g: Geste) async {
        let id = g.absence.id
        var corpsFin: ChangerFinAbsenceBody?
        switch g {
        case .prolonger, .ecourter:
            guard let c = AbsencesPersonnel.corpsFin(dateGeste) else {
                erreurGeste = "Écrivez le jour comme 05/12/2026."
                geste = g
                return
            }
            corpsFin = c
        default: break
        }
        erreurGeste = nil
        let ok = await ecrire({
            switch g {
            case .annuler:
                _ = try await modele.cles.executer("annuler:\(id)") { k in try await modele.client!.annulerAbsence(id, cle: k) }
            case .confirmer:
                _ = try await modele.cles.executer("confirmer:\(id)") { k in try await modele.client!.confirmerAbsence(id, cle: k) }
            case .prolonger:
                let c = corpsFin!
                _ = try await modele.cles.executer(AbsencesPersonnel.intentionChangerFin("prolonger", id, c)) { k in try await modele.client!.prolongerAbsence(id, c, cle: k) }
            case .ecourter:
                let c = corpsFin!
                _ = try await modele.cles.executer(AbsencesPersonnel.intentionChangerFin("ecourter", id, c)) { k in try await modele.client!.ecourterAbsence(id, c, cle: k) }
            }
        }, surErreur: { erreurGeste = $0; erreur = $0 })
        if ok { geste = nil }
    }
}
#endif
