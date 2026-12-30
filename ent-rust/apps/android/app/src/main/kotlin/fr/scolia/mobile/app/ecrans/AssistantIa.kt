package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AssistantIa
import fr.scolia.mobile.core.AbsenceAnnoncee
import fr.scolia.mobile.core.AssistantMetiers
import fr.scolia.mobile.core.Dictee
import fr.scolia.mobile.core.PropositionAbsenceIa
import fr.scolia.mobile.core.lireAbsenceIa
import fr.scolia.mobile.core.preparerEtapeAbsenceIa
import fr.scolia.mobile.core.preparerBrouillonIa
import fr.scolia.mobile.core.MetierIa
import fr.scolia.mobile.core.choixMetierIa
import fr.scolia.mobile.core.lancerMetierIa
import fr.scolia.mobile.core.metiersIa
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.PlansIa
import fr.scolia.mobile.core.abandonnerBrouillonIa
import fr.scolia.mobile.core.brouillonIa
import fr.scolia.mobile.core.confirmerBrouillonIa
import fr.scolia.mobile.core.consommationIa
import fr.scolia.mobile.core.conversationIa
import fr.scolia.mobile.core.conversationsIa
import fr.scolia.mobile.core.effacerConversationIa
import fr.scolia.mobile.core.etatIa
import fr.scolia.mobile.core.lancerTacheIa
import fr.scolia.mobile.core.preparerMessageIa
import fr.scolia.mobile.core.questionDocumentIa
import fr.scolia.mobile.core.retenirElementIa
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Assistant » (une ligne dans [RegistreEcrans]). */
val ecranAssistantIa = EcranDeclare(AssistantIa.MODULE) { m, _, _ -> EcranAssistantIa(m) }

// Assistant IA (socle 30, CH9b) : l'assistant du personnel, en version quotidienne. Quatre usages (reformuler un texte, poser
// une question aux documents de l'établissement, préparer la réponse à un fil de messagerie, relire ses conversations) et la
// carte de confirmation d'un brouillon. La mention « assistant automatique » reste affichée ; le texte du modèle est rendu en
// texte ; rien n'est gardé sur l'appareil. L'assistant ne confirme jamais à la place de la personne et le serveur re-vérifie.

private fun <T> direct(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/** Une écriture : une intention, une clé d'idempotence ; le refus du serveur est lu tel quel (`erreur`). */
internal suspend fun <T> ecrire(modele: AppModele, intention: String, appel: suspend (String) -> T): Pair<T?, String?> =
    try {
        modele.cles.executer(intention) { k -> appel(k) } to null
    } catch (e: ErreurApi.NonAuthentifie) {
        modele.sessionPerdue()
        null to null
    } catch (e: ErreurApi.AppliTropAncienne) {
        MiseAJour.exiger(e.message)
        null to e.message
    } catch (e: kotlinx.coroutines.CancellationException) {
        throw e
    } catch (e: Exception) {
        null to (e.message ?: "L'opération n'a pas abouti.")
    }

@Composable
fun EcranAssistantIa(modele: AppModele) {
    var vue by rememberSaveable { mutableStateOf("accueil") }
    // Enchaînement d'où la carte a été ouverte : on y revient après elle.
    var plan by rememberSaveable { mutableStateOf<String?>(null) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Assistant")
        // Mention permanente (art. 50 du règlement européen sur l'IA) : jamais masquée, même hors ligne ou en erreur.
        Text(AssistantIa.MENTION_PAR_DEFAUT, Modifier.testTag("ia-mention"), style = MaterialTheme.typography.bodySmall)
        if (vue != "accueil") {
            OutlinedButton({ vue = "accueil"; plan = null }, Modifier.heightIn(min = 48.dp).testTag("ia-retour")) { Text("Retour à l'assistant") }
        }
        when {
            vue == "accueil" -> Accueil(modele) { vue = it }
            vue == "reformuler" -> Reformuler(modele)
            vue == "question" -> Question(modele)
            vue == "message" -> PreparerMessage(modele) { id -> vue = "brouillon:$id" }
            vue == "conversations" -> Conversations(modele)
            vue == "suite" -> PlansAssistant(modele) { id -> plan = id; vue = "plan:$id" }
            vue.startsWith("plan:") -> PlanAssistant(modele, vue.removePrefix("plan:")) { id -> vue = "brouillon:$id" }
            vue == "metiers" -> Metiers(modele)
            vue.startsWith("brouillon:") -> Brouillon(modele, vue.removePrefix("brouillon:")) { vue = plan?.let { "plan:$it" } ?: "accueil" }
            vue == "absence" -> Absence(modele) { id -> vue = "brouillon:$id" }
            else -> { vue = "accueil" }
        }
    }
}

@Composable
private fun Accueil(modele: AppModele, aller: (String) -> Unit) {
    Chargeur("ia-etat", modele::sessionPerdue, { direct(modele.client!!.etatIa()) }) { e, _ -> Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(AssistantIa.resumeEtat(e), Modifier.testTag("ia-resume"))
        Chargeur("ia-quota", modele::sessionPerdue, { direct(modele.client!!.consommationIa()) }) { c, _ ->
            Text(AssistantIa.libelleQuota(c), Modifier.testTag("ia-quota"), style = MaterialTheme.typography.bodySmall)
        }
        if (AssistantIa.tacheOuverte(e, AssistantIa.TACHE_REFORMULER)) Entree("Reformuler un texte", "ia-aller-reformuler") { aller("reformuler") }
        if (AssistantIa.tacheOuverte(e, AssistantIa.TACHE_QUESTION)) Entree("Poser une question aux documents", "ia-aller-question") { aller("question") }
        if (AssistantIa.tacheOuverte(e, AssistantIa.TACHE_MESSAGE)) Entree("Préparer une réponse à un message", "ia-aller-message") { aller("message") }
        Chargeur("ia-droits", modele::sessionPerdue, { direct(modele.client!!.mesDroits()) }) { d, _ ->
            if (AbsenceAnnoncee.ouverte(d)) Entree("Enregistrer une absence annoncée", "ia-aller-absence") { aller("absence") }
        }
        Entree("L'assistant par domaine", "ia-aller-metiers") { aller("metiers") }
        Entree(PlansIa.TITRE, "ia-aller-suite") { aller("suite") }
        Entree("Mes conversations", "ia-aller-conversations") { aller("conversations") }
    } }
}

@Composable
private fun Entree(libelle: String, tag: String, ouvrir: () -> Unit) {
    Button(ouvrir, Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag(tag)) { Text(libelle) }
}

@Composable
private fun Reformuler(modele: AppModele) {
    var saisie by rememberSaveable { mutableStateOf("") }
    var reponse by remember { mutableStateOf<fr.scolia.mobile.core.ReponseTacheIa?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    val texte = AssistantIa.texteValide(saisie)
    Titre("Reformuler un texte")
    Text("N'écrivez aucune donnée d'élève : le texte est confié tel quel à l'assistant.", style = MaterialTheme.typography.bodySmall)
    OutlinedTextField(
        saisie, { saisie = it.take(AssistantIa.TEXTE_MAX); reponse = null },
        label = { Text("Votre texte") }, minLines = 4,
        supportingText = { Text(AssistantIa.compteur(saisie)) },
        modifier = Modifier.fillMaxWidth().testTag("ia-reformuler-texte"),
    )
    BoutonDictee { saisie = Dictee.ajouter(saisie, it, AssistantIa.TEXTE_MAX); reponse = null }
    Button(
        enabled = texte != null && !envoi,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ia-reformuler-envoyer"),
        onClick = {
            envoi = true; erreur = null
            portee.launch {
                val (r, e) = ecrire(modele, "ia-reformule:${texte.hashCode()}") { k -> modele.client!!.lancerTacheIa(AssistantIa.TACHE_REFORMULER, texte!!, k) }
                reponse = r; erreur = e; envoi = false
            }
        },
    ) { Text("Reformuler") }
    erreur?.let { Text(it, Modifier.testTag("ia-erreur"), color = MaterialTheme.colorScheme.error) }
    reponse?.let { r ->
        HorizontalDivider()
        // Rendu en texte, jamais en HTML.
        Text(r.texte, Modifier.testTag("ia-reponse"))
        Text("${AssistantIa.libelleMode(r)}. ${AssistantIa.mention(r.mention)}", style = MaterialTheme.typography.bodySmall)
    }
}

@Composable
private fun Question(modele: AppModele) {
    var saisie by rememberSaveable { mutableStateOf("") }
    var reponse by remember { mutableStateOf<fr.scolia.mobile.core.ReponseDocumentIa?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    val texte = AssistantIa.texteValide(saisie)
    Titre("Une question aux documents")
    Text("Réponse à partir des documents validés de l'établissement, avec leurs sources.", style = MaterialTheme.typography.bodySmall)
    OutlinedTextField(
        saisie, { saisie = it.take(AssistantIa.TEXTE_MAX); reponse = null },
        label = { Text("Votre question") }, minLines = 2,
        modifier = Modifier.fillMaxWidth().testTag("ia-question-texte"),
    )
    BoutonDictee { saisie = Dictee.ajouter(saisie, it, AssistantIa.TEXTE_MAX); reponse = null }
    Button(
        enabled = texte != null && !envoi,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ia-question-envoyer"),
        onClick = {
            envoi = true; erreur = null
            portee.launch {
                val (r, e) = ecrire(modele, "ia-question:${texte.hashCode()}") { k -> modele.client!!.questionDocumentIa(texte!!, k) }
                reponse = r; erreur = e; envoi = false
            }
        },
    ) { Text("Chercher") }
    erreur?.let { Text(it, Modifier.testTag("ia-erreur"), color = MaterialTheme.colorScheme.error) }
    reponse?.let { r ->
        HorizontalDivider()
        Text(AssistantIa.resumeQuestion(r), Modifier.testTag("ia-reponse"))
        r.sources.forEach { s -> Ligne(AssistantIa.libelleSource(s), s.extrait.ifBlank { null }, modifier = Modifier.testTag("ia-source-${s.id}")) }
        Text(AssistantIa.mention(r.mention), style = MaterialTheme.typography.bodySmall)
    }
}

@Composable
private fun PreparerMessage(modele: AppModele, ouvrirCarte: (String) -> Unit) {
    var filChoisi by rememberSaveable { mutableStateOf<String?>(null) }
    var consigne by rememberSaveable { mutableStateOf("") }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    val texte = AssistantIa.texteValide(consigne)
    Titre("Préparer une réponse")
    Text("L'assistant rédige un brouillon : rien n'est envoyé avant que vous le confirmiez sur sa carte.", style = MaterialTheme.typography.bodySmall)
    Chargeur("ia-fils", modele::sessionPerdue, { direct(modele.client!!.fils().filter { !it.archive }.take(30)) }) { l, _ ->
        if (l.isEmpty()) Text("Aucun fil de messagerie à répondre.")
        l.forEach { f ->
            val choisi = f.id == filChoisi
            Ligne(f.sujet, f.eleveLabel, if (choisi) "choisi" else null, Modifier.testTag("ia-fil-${f.id}"))
            if (!choisi) OutlinedButton({ filChoisi = f.id }, Modifier.heightIn(min = 48.dp).testTag("ia-fil-choisir-${f.id}")) { Text("Répondre à ce fil") }
            HorizontalDivider()
        }
    }
    OutlinedTextField(
        consigne, { consigne = it.take(AssistantIa.TEXTE_MAX) },
        label = { Text("Votre consigne (ce que vous voulez répondre)") }, minLines = 3,
        modifier = Modifier.fillMaxWidth().testTag("ia-message-consigne"),
    )
    BoutonDictee { consigne = Dictee.ajouter(consigne, it, AssistantIa.TEXTE_MAX) }
    Button(
        enabled = texte != null && filChoisi != null && !envoi,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ia-message-envoyer"),
        onClick = {
            val fil = filChoisi ?: return@Button
            envoi = true; erreur = null
            portee.launch {
                val (r, e) = ecrire(modele, AssistantIa.intentionMessage(fil, texte!!)) { k -> modele.client!!.preparerMessageIa(fil, texte, k) }
                envoi = false; erreur = e
                r?.let { ouvrirCarte(it.brouillonId) }
            }
        },
    ) { Text("Préparer le brouillon") }
    erreur?.let { Text(it, Modifier.testTag("ia-erreur"), color = MaterialTheme.colorScheme.error) }
}

@Composable
internal fun Absence(modele: AppModele, etape: Pair<String, Int>? = null, ouvrirCarte: (String) -> Unit) {
    var phrase by rememberSaveable { mutableStateOf("") }
    var lu by remember { mutableStateOf<PropositionAbsenceIa?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    Titre("Absence annoncée")
    Text("Recopiez ou dictez ce que la famille vient de dire. La phrase n'est envoyée à aucun modèle et rien n'est enregistré avant votre confirmation.", style = MaterialTheme.typography.bodySmall)
    OutlinedTextField(
        phrase, { phrase = it.take(AbsenceAnnoncee.PHRASE_MAX); lu = null },
        label = { Text("Par exemple : Léo sera absent demain matin") }, minLines = 3,
        modifier = Modifier.fillMaxWidth().testTag("ia-absence-phrase"),
    )
    Button(
        enabled = phrase.isNotBlank() && !envoi,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ia-absence-lire"),
        onClick = {
            envoi = true; erreur = null; lu = null
            portee.launch {
                val (r, e) = ecrire(modele, "ia-absence-lire") { _ -> modele.client!!.lireAbsenceIa(phrase.trim()) }
                envoi = false; erreur = e; lu = r
            }
        },
    ) { Text("Lire la phrase") }
    erreur?.let { Text(it, Modifier.testTag("ia-erreur"), color = MaterialTheme.colorScheme.error) }
    val p = lu ?: return
    val refus = p.refus
    if (refus != null) {
        Text(AbsenceAnnoncee.refus(refus), Modifier.testTag("ia-absence-refus"))
        return
    }
    if (p.eleves.isEmpty()) {
        Text("Aucun élève reconnu. Ajoutez son prénom et son nom à la phrase.", Modifier.testTag("ia-absence-aucun"))
        return
    }
    PropositionAbsence(modele, p, etape, ouvrirCarte)
}

@Composable
private fun PropositionAbsence(modele: AppModele, p: PropositionAbsenceIa, etape: Pair<String, Int>?, ouvrirCarte: (String) -> Unit) {
    var eleve by remember(p) { mutableStateOf(if (p.aChoisir) null else p.eleves.first().id) }
    var appelant by remember(p) { mutableStateOf<String?>(null) }
    var debut by remember(p) { mutableStateOf(p.debut.orEmpty()) }
    var fin by remember(p) { mutableStateOf(p.fin.orEmpty()) }
    var moment by remember(p) { mutableStateOf(p.moment) }
    var motif by remember(p) { mutableStateOf<String?>(null) }
    var erreur by remember(p) { mutableStateOf<String?>(null) }
    var envoi by remember(p) { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    Titre("Proposition à vérifier")
    Text("Élève")
    p.eleves.forEach { e -> ChoixAbsence(AbsenceAnnoncee.libelleEleve(e), e.id == eleve, "ia-absence-eleve-${e.id}") { eleve = e.id; appelant = null } }
    p.eleves.firstOrNull { it.id == eleve }?.let { e ->
        Text("Qui prévient ?")
        if (e.appelants.isEmpty()) Text("Aucun responsable avec un compte pour cet élève : passez par l'écran des absences.")
        e.appelants.forEach { a -> ChoixAbsence(a.nom, a.id == appelant, "ia-absence-appelant-${a.id}") { appelant = a.id } }
    }
    OutlinedTextField(debut, { debut = it.take(10) }, label = { Text("Du (AAAA-MM-JJ)") }, modifier = Modifier.fillMaxWidth().testTag("ia-absence-debut"))
    OutlinedTextField(fin, { fin = it.take(10) }, label = { Text("Au (AAAA-MM-JJ)") }, modifier = Modifier.fillMaxWidth().testTag("ia-absence-fin"))
    Text("Durée")
    AbsenceAnnoncee.MOMENTS.forEach { (code, libelle) -> ChoixAbsence(libelle, code == moment, "ia-absence-moment-$code") { moment = code } }
    Text("Motif")
    p.motifs.forEach { m -> ChoixAbsence(m.libelle, m.code == motif, "ia-absence-motif-${m.code}") { motif = m.code } }
    Button(
        enabled = !envoi,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ia-absence-preparer"),
        onClick = {
            val d = AbsenceAnnoncee.demande(eleve, appelant, debut, fin, moment, motif)
            val corps = d.corps
            if (corps == null) {
                erreur = d.manque
                return@Button
            }
            envoi = true; erreur = null
            portee.launch {
                val (r, e) = ecrire(modele, "ia-absence:${etape?.first}:${etape?.second}:${corps.hashCode()}") { k ->
                    if (etape == null) modele.client!!.preparerBrouillonIa(corps, k).id
                    else modele.client!!.preparerEtapeAbsenceIa(etape.first, etape.second, corps, k)
                }
                envoi = false; erreur = e
                r?.let(ouvrirCarte)
            }
        },
    ) { Text("Préparer la confirmation") }
    erreur?.let { Text(it, Modifier.testTag("ia-absence-manque"), color = MaterialTheme.colorScheme.error) }
}

@Composable
private fun ChoixAbsence(libelle: String, choisi: Boolean, tag: String, choisir: () -> Unit) {
    OutlinedButton(choisir, Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag(tag)) { Text(if (choisi) "✓ $libelle" else libelle) }
}

@Composable
private fun Brouillon(modele: AppModele, id: String, termine: () -> Unit) {
    var version by remember { mutableIntStateOf(0) }
    var message by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    Titre("Brouillon à confirmer")
    Chargeur("ia-brouillon-$id-$version", modele::sessionPerdue, { direct(modele.client!!.brouillonIa(id)) }) { b, _ ->
        Text(AssistantIa.libelleEtatBrouillon(b), Modifier.testTag("ia-brouillon-etat"), style = MaterialTheme.typography.titleMedium)
        Text(AssistantIa.libelleNiveau(b.niveau), style = MaterialTheme.typography.bodySmall)
        // Aperçu rédigé par le serveur, rendu en texte.
        Text(b.apercu, Modifier.testTag("ia-brouillon-apercu"))
        b.elements.sortedBy { it.rang }.forEach { el ->
            androidx.compose.foundation.layout.Row(Modifier.heightIn(min = 48.dp), verticalAlignment = androidx.compose.ui.Alignment.CenterVertically) {
                Checkbox(
                    checked = el.retenu,
                    enabled = b.etat == "propose" && !envoi,
                    onCheckedChange = { retenu ->
                        envoi = true
                        portee.launch {
                            val (_, e) = ecrire(modele, AssistantIa.intentionElement(id, el.rang) + ":$retenu") { k -> modele.client!!.retenirElementIa(id, el.rang, retenu, k) }
                            message = e; envoi = false; version++
                        }
                    },
                    modifier = Modifier.testTag("ia-element-${el.rang}"),
                )
                Text(el.apercu)
            }
        }
        message?.let { Text(it, Modifier.testTag("ia-brouillon-message")) }
        if (b.etat == "propose") {
            Button(
                enabled = AssistantIa.confirmable(b) && !envoi,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ia-confirmer"),
                onClick = {
                    envoi = true
                    portee.launch {
                        val (r, e) = ecrire(modele, AssistantIa.intentionConfirmation(id)) { k -> modele.client!!.confirmerBrouillonIa(id, k) }
                        message = e ?: r?.let(AssistantIa::messageIssue); envoi = false; version++
                    }
                },
            ) { Text("Confirmer") }
            OutlinedButton(
                enabled = !envoi,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ia-abandonner"),
                onClick = {
                    envoi = true
                    portee.launch {
                        val (_, e) = ecrire(modele, AssistantIa.intentionAbandon(id)) { k -> modele.client!!.abandonnerBrouillonIa(id, k) }
                        envoi = false
                        if (e == null) termine() else { message = e; version++ }
                    }
                },
            ) { Text("Abandonner") }
        }
        Text(AssistantIa.mention(b.mention), style = MaterialTheme.typography.bodySmall)
    }
}

@Composable
private fun Conversations(modele: AppModele) {
    var ouverte by rememberSaveable { mutableStateOf<String?>(null) }
    var version by remember { mutableIntStateOf(0) }
    var message by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    val id = ouverte
    if (id != null) {
        Chargeur("ia-conv-$id", modele::sessionPerdue, { direct(modele.client!!.conversationIa(id)) }) { c, _ ->
            Titre(AssistantIa.titreConversation(c.conversation))
            Text(AssistantIa.detailConversation(c.conversation), style = MaterialTheme.typography.bodySmall)
            AssistantIa.messagesTries(c.messages).forEach { m ->
                Ligne(AssistantIa.libelleAuteur(m), m.contenu, modifier = Modifier.testTag("ia-message-${m.rang}"))
                HorizontalDivider()
            }
            Text(AssistantIa.mention(c.mention), style = MaterialTheme.typography.bodySmall)
            OutlinedButton({ ouverte = null; version++ }, Modifier.heightIn(min = 48.dp).testTag("ia-conv-fermer")) { Text("Retour aux conversations") }
            Button(
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ia-conv-effacer"),
                onClick = {
                    portee.launch {
                        val (_, e) = ecrire(modele, AssistantIa.intentionEfface(id)) { k -> modele.client!!.effacerConversationIa(id, k) }
                        message = e ?: "Conversation effacée."
                        if (e == null) ouverte = null
                        version++
                    }
                },
            ) { Text("Effacer cette conversation") }
        }
    } else {
        Titre("Mes conversations")
        message?.let { Text(it, Modifier.testTag("ia-conv-message"), style = MaterialTheme.typography.bodySmall) }
        Chargeur("ia-convs-$version", modele::sessionPerdue, { direct(AssistantIa.conversationsTriees(modele.client!!.conversationsIa())) }) { l, _ ->
            if (l.isEmpty()) Text("Aucune conversation.")
            l.forEach { c ->
                Ligne(AssistantIa.titreConversation(c), AssistantIa.detailConversation(c), modifier = Modifier.testTag("ia-conv-${c.id}"))
                OutlinedButton({ ouverte = c.id }, Modifier.heightIn(min = 48.dp).testTag("ia-conv-ouvrir-${c.id}")) { Text("Ouvrir") }
                HorizontalDivider()
            }
        }
    }
}

@Composable
private fun Metiers(modele: AppModele) {
    var choisi by remember { mutableStateOf<MetierIa?>(null) }
    val m = choisi
    if (m == null) {
        Titre("L'assistant par domaine")
        Chargeur("ia-metiers", modele::sessionPerdue, { direct(modele.client!!.metiersIa()) }) { l, _ ->
            if (l.isEmpty()) Text("Aucune fonction ne vous est ouverte.")
            AssistantMetiers.parDomaine(l).forEach { (domaine, fonctions) ->
                Text(domaine, style = MaterialTheme.typography.titleMedium)
                fonctions.forEach { f -> Entree(f.libelle, "ia-metier-${f.code}") { choisi = f } }
            }
        }
    } else {
        OutlinedButton({ choisi = null }, Modifier.heightIn(min = 48.dp).testTag("ia-metiers-retour")) { Text("Toutes les fonctions") }
        FormulaireMetier(modele, m)
    }
}

@Composable
private fun FormulaireMetier(modele: AppModele, m: MetierIa) {
    var recherche by rememberSaveable(m.code) { mutableStateOf("") }
    var cible by rememberSaveable(m.code) { mutableStateOf<String?>(null) }
    var saisie by rememberSaveable(m.code) { mutableStateOf("") }
    var reponse by remember(m.code) { mutableStateOf<fr.scolia.mobile.core.ReponseTacheIa?>(null) }
    var erreur by remember(m.code) { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    val demande = AssistantMetiers.demande(m, cible, saisie)
    Titre(m.libelle)
    Text(m.description, style = MaterialTheme.typography.bodySmall)
    if (m.cible == "eleve") {
        OutlinedTextField(
            recherche, { recherche = it; cible = null; reponse = null },
            label = { Text("Nom de l'élève") }, singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag("ia-metier-recherche"),
        )
    }
    if (AssistantMetiers.chercheChoix(m, recherche)) {
        Chargeur("ia-choix-${m.code}-${recherche.trim()}", modele::sessionPerdue, { direct(modele.client!!.choixMetierIa(m.code, recherche.trim())) }) { l, _ ->
            if (l.isEmpty()) Text("Aucun résultat.")
            l.forEach { c ->
                OutlinedButton({ cible = c.id; reponse = null }, Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ia-choix-${c.id}")) {
                    Text(if (cible == c.id) "✓ ${c.libelle}" else c.libelle)
                }
            }
        }
    }
    m.saisie?.let { libelle ->
        OutlinedTextField(
            saisie, { saisie = it.take(AssistantIa.TEXTE_MAX); reponse = null },
            label = { Text(libelle) }, minLines = 4,
            supportingText = { Text(AssistantIa.compteur(saisie)) },
            modifier = Modifier.fillMaxWidth().testTag("ia-metier-texte"),
        )
    }
    Button(
        enabled = demande != null && !envoi,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ia-metier-lancer"),
        onClick = {
            val d = demande ?: return@Button
            envoi = true; erreur = null
            portee.launch {
                val (r, e) = ecrire(modele, "ia-metier:${m.code}:${d.hashCode()}") { k -> modele.client!!.lancerMetierIa(m.code, d, k) }
                reponse = r; erreur = e; envoi = false
            }
        },
    ) { Text("Lancer") }
    erreur?.let { Text(it, Modifier.testTag("ia-erreur"), color = MaterialTheme.colorScheme.error) }
    reponse?.let { r ->
        HorizontalDivider()
        Text(r.texte, Modifier.testTag("ia-reponse"))
        Text("${AssistantIa.libelleMode(r)}. ${AssistantIa.mention(r.mention)}", style = MaterialTheme.typography.bodySmall)
    }
}
