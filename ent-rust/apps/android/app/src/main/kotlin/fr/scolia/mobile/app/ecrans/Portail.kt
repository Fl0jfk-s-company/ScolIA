package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.Checkbox
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.BandeauHorsLigne
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.EcrireRappel
import fr.scolia.mobile.core.EnvoyerRetour
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.PageAujourdhui
import fr.scolia.mobile.core.Portail
import fr.scolia.mobile.core.PreferencesPortail
import fr.scolia.mobile.core.ReglerPortail
import fr.scolia.mobile.core.creerRappel
import fr.scolia.mobile.core.envoyerRetour
import fr.scolia.mobile.core.mesRappels
import fr.scolia.mobile.core.mesRetours
import fr.scolia.mobile.core.modifierRappel
import fr.scolia.mobile.core.preferencesPortail
import fr.scolia.mobile.core.reglerPortail
import fr.scolia.mobile.core.supprimerRappel
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/** Écran « Mon accueil » (une ligne dans [RegistreEcrans]). */
val ecranMonAccueil = EcranDeclare(Portail.MODULE) { m, _, _ -> EcranMonAccueil(m) }

/**
 * « Aujourd'hui » (socle 29, P8) : les tuiles composées par le serveur, dans la langue de la personne. Gardées chiffrées 24 h
 * au plus pour une consultation sans réseau. Une panne ne masque pas le reste de l'accueil : la section le dit et s'arrête là.
 */
@Composable
fun SectionAujourdhui(modele: AppModele) {
    val lecteur = modele.lecteur ?: return
    var discret by remember { mutableStateOf<Boolean?>(null) }
    var lecture by remember { mutableStateOf<Lecture<PageAujourdhui>?>(null) }
    var panne by remember { mutableStateOf(false) }
    LaunchedEffect(discret, modele.versionPortail) {
        panne = false
        try {
            lecture = lecteur.lire(Portail.chemin(discret), PageAujourdhui.serializer())
            modele.actualiserPortail()
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: ErreurApi.AppliTropAncienne) {
            MiseAJour.exiger(e.message)
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            panne = true
        }
    }
    val l = lecture
    if (panne && l == null) {
        Text("Votre journée est indisponible pour le moment.", Modifier.testTag("aujourdhui-panne"), style = MaterialTheme.typography.bodySmall)
        return
    }
    val p = l?.valeur ?: return
    Column(Modifier.testTag("aujourdhui"), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (l.horsLigne) BandeauHorsLigne(l.horodatageMs)
        p.alerte?.let { a ->
            Card(Modifier.fillMaxWidth().testTag("aujourdhui-alerte")) {
                Column(Modifier.padding(16.dp)) {
                    Text("Consigne officielle", style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.error)
                    Text(a.consigne)
                }
            }
        }
        (p.bandeaux + p.bandeauxReplies).forEach { b -> Text("${Portail.prefixe(b.gravite)} : ${b.texte}", Modifier.testTag("bandeau-${b.code}")) }
        Portail.utiles(p).forEach { t ->
            Card(Modifier.fillMaxWidth().testTag("tuile-${t.code}")) {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(t.titre, style = MaterialTheme.typography.titleMedium)
                    Portail.principal(t).takeIf { it.isNotBlank() }?.let { Text(it) }
                    t.lignes.forEach { x -> Ligne(x.libelle, x.detail.orEmpty()) }
                }
            }
        }
        val liens = LocalUriHandler.current
        p.liens.filter { it.lien.startsWith("https://") }.forEach { x ->
            TextButton({ liens.openUri(x.lien) }, Modifier.heightIn(min = 48.dp)) { Text("${x.libelle} (s'ouvre dans le navigateur)") }
        }
        if (p.alerte == null) {
            TextButton({ discret = !p.modeDiscret }, Modifier.heightIn(min = 48.dp).testTag("aujourdhui-discret")) {
                Text(Portail.traduire(modele.dictionnaire, Portail.boutonDetail(p.modeDiscret)))
            }
        }
    }
}

/** Mes rappels, mes réglages, et signaler un problème. L'ordre des tuiles se règle sur le web. */
@Composable
fun EcranMonAccueil(modele: AppModele) {
    var message by remember { mutableStateOf<String?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    val agir: (String, suspend () -> Unit) -> Unit = { ok, bloc -> geste(modele, portee, { envoi = it }, { erreur = it }) { bloc(); message = ok } }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        MessageErreur(erreur)
        message?.let { Text(it, Modifier.testTag("accueil-succes")) }
        MesRappels(modele, envoi, agir)
        HorizontalDivider()
        MesReglages(modele, envoi, agir)
        HorizontalDivider()
        Signaler(modele, envoi, agir)
        Text(Portail.MENTION_ACCESSIBILITE, style = MaterialTheme.typography.bodySmall)
        Text("L'ordre de votre accueil se règle sur le web, dans « Mon accueil ».", style = MaterialTheme.typography.bodySmall)
    }
}

internal fun geste(modele: AppModele, portee: CoroutineScope, envoi: (Boolean) -> Unit, erreur: (String?) -> Unit, bloc: suspend () -> Unit) {
    envoi(true)
    portee.launch {
        erreur(null)
        try {
            bloc()
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: ErreurApi.AppliTropAncienne) {
            MiseAJour.exiger(e.message)
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            erreur(e.message ?: "L'opération n'a pas abouti.")
        } finally {
            envoi(false)
        }
    }
}

@Composable
private fun MesRappels(modele: AppModele, envoi: Boolean, agir: (String, suspend () -> Unit) -> Unit) {
    var texte by remember { mutableStateOf("") }
    var echeance by remember { mutableStateOf("") }
    val date = Portail.date(echeance)
    val valide = Portail.rappelValide(texte)
    Titre("Mes rappels")
    Text("Vous seul les lisez. Ils s'effacent à la fin de l'année scolaire.", style = MaterialTheme.typography.bodySmall)
    Chargeur("mes-rappels", modele::sessionPerdue, { Lecture(modele.client!!.mesRappels(), false, System.currentTimeMillis()) }) { l, recharger ->
        if (l.isEmpty()) Text(Portail.AUCUN_RAPPEL, Modifier.testTag("rappels-vide"))
        l.forEach { r ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                Checkbox(
                    checked = r.fait,
                    enabled = !envoi,
                    onCheckedChange = {
                        val corps = Portail.basculer(r)
                        agir(if (corps.fait) "Rappel fait." else "Rappel à refaire.") {
                            modele.cles.executer("rappel:${r.id}:${corps.fait}") { k -> modele.client!!.modifierRappel(r.id, corps, k) }
                            recharger()
                        }
                    },
                    modifier = Modifier.semantics { contentDescription = "Fait : ${r.texte}" }.testTag("rappel-${r.id}"),
                )
                Column(Modifier.weight(1f)) {
                    Text(r.texte, textDecoration = if (r.fait) TextDecoration.LineThrough else null)
                    Portail.detailRappel(r).takeIf { it.isNotBlank() }?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
                }
                TextButton(
                    { agir("Rappel supprimé.") { modele.client!!.supprimerRappel(r.id); recharger() } },
                    Modifier.semantics { contentDescription = "Supprimer : ${r.texte}" },
                    enabled = !envoi,
                ) { Text("Supprimer") }
            }
        }
        OutlinedTextField(texte, { texte = it.take(Portail.RAPPEL_MAX) }, label = { Text("À ne pas oublier") }, modifier = Modifier.fillMaxWidth().testTag("rappel-texte"))
        OutlinedTextField(
            echeance, { echeance = it.take(10) }, label = { Text("Pour le (JJ/MM/AAAA, facultatif)") },
            isError = date.isFailure, singleLine = true, modifier = Modifier.fillMaxWidth(),
        )
        Button(
            {
                val corps = EcrireRappel(valide!!, date.getOrNull())
                agir("Rappel ajouté.") {
                    modele.cles.executer("rappel-creer:${corps.texte}:${corps.echeanceLe}") { k -> modele.client!!.creerRappel(corps, k) }
                    texte = ""
                    echeance = ""
                    recharger()
                }
            },
            Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("rappel-ajouter"),
            enabled = !envoi && valide != null && date.isSuccess,
        ) { Text("Ajouter") }
    }
}

@Composable
private fun MesReglages(modele: AppModele, envoi: Boolean, agir: (String, suspend () -> Unit) -> Unit) {
    Titre("Mes réglages")
    Chargeur("mon-accueil", modele::sessionPerdue, { Lecture(modele.client!!.preferencesPortail(), false, System.currentTimeMillis()) }) { lues, _ ->
        var p by remember(lues) { mutableStateOf<PreferencesPortail>(lues) }
        val regler: (ReglerPortail) -> Unit = { corps ->
            agir("Réglage enregistré.") {
                p = modele.client!!.reglerPortail(corps)
                modele.portailChange()
            }
        }
        if (p.langues.size > 1) {
            Text("Langue de l'accueil")
            p.langues.forEach { l ->
                FilterChip(
                    selected = p.langue == l.code, enabled = !envoi, onClick = { regler(ReglerPortail(langue = l.code)) },
                    label = { Text(l.nom) }, modifier = Modifier.heightIn(min = 48.dp).testTag("langue-${l.code}"),
                )
            }
        }
        Interrupteur("Mode discret : seulement des nombres sur l'accueil", p.modeDiscret, envoi) { regler(ReglerPortail(modeDiscret = it)) }
        Interrupteur("Ne pas laisser l'assistant lire mon accueil", p.iaExclue, envoi) { regler(ReglerPortail(iaExclue = it)) }
        Interrupteur("Ne pas compter mes ouvertures d'écran (le comptage ne dit jamais qui)", p.mesureRefusee, envoi) { regler(ReglerPortail(mesureRefusee = it)) }
    }
}

@Composable
private fun Interrupteur(libelle: String, actif: Boolean, envoi: Boolean, changer: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(libelle, Modifier.weight(1f))
        Switch(actif, changer, enabled = !envoi, modifier = Modifier.semantics { contentDescription = libelle })
    }
}

@Composable
private fun Signaler(modele: AppModele, envoi: Boolean, agir: (String, suspend () -> Unit) -> Unit) {
    var nature by remember { mutableStateOf("probleme") }
    var texte by remember { mutableStateOf("") }
    var version by remember { mutableIntStateOf(0) }
    Titre("Signaler un problème ou proposer une idée")
    Text("N'écrivez aucune donnée personnelle ici : pour parler d'un élève, utilisez la messagerie.", style = MaterialTheme.typography.bodySmall)
    Portail.NATURES.forEach { (code, nom) ->
        FilterChip(selected = nature == code, onClick = { nature = code }, label = { Text(nom) }, modifier = Modifier.heightIn(min = 48.dp))
    }
    OutlinedTextField(texte, { texte = it.take(1000) }, label = { Text("Votre message") }, modifier = Modifier.fillMaxWidth().testTag("retour-texte"))
    Button(
        {
            val corps = EnvoyerRetour(nature, "mobile", texte.trim())
            agir(Portail.MERCI) {
                modele.cles.executer("retour:$nature:${corps.texte}") { k -> modele.client!!.envoyerRetour(corps, k) }
                texte = ""
                version++
            }
        },
        Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("retour-envoyer"),
        enabled = !envoi && texte.isNotBlank(),
    ) { Text("Envoyer") }
    Chargeur("retours-$version", modele::sessionPerdue, { Lecture(modele.client!!.mesRetours(), false, System.currentTimeMillis()) }) { l, _ ->
        l.take(10).forEach { r ->
            Ligne(r.texte, Portail.libelleEtatRetour(r.etat) + (r.reponse?.let { " · Réponse : $it" } ?: ""))
        }
    }
}
