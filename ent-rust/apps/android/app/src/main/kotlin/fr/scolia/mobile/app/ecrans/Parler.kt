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
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_PARLER
import fr.scolia.mobile.core.ParlerQuelquun
import fr.scolia.mobile.core.adultesDeConfiance
import fr.scolia.mobile.core.destinatairesSuivi
import fr.scolia.mobile.core.faireDemandeSuivi
import fr.scolia.mobile.core.mesDemandesSuivi
import fr.scolia.mobile.core.repondreRdvSuivi
import kotlinx.coroutines.launch

/**
 * « Je voudrais parler à quelqu'un » (socle 36, SO4), pour l'élève : les numéros d'urgence et la promesse de confidentialité
 * passent avant le formulaire ; aucun motif n'est demandé ; l'élève voit ses demandes, les réponses et ses rendez-vous.
 * Aucune lecture ni écriture ne passe par le cache hors ligne ; une coupure rejoue la même clé (aucun doublon).
 */
@Composable
fun EcranParler(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var destinataire by remember { mutableStateOf("psy") }
    var adulte by remember { mutableStateOf<String?>(null) }
    var camarade by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf("") }
    var tente by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var resultat by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    fun gerer(e: Exception) {
        when (e) {
            is ErreurApi.NonAuthentifie -> modele.sessionPerdue()
            is ErreurApi.AppliTropAncienne -> MiseAJour.exiger(e.message)
            is ErreurApi.HorsLigne -> erreur = "Pas de réseau : ta demande n'est pas partie. Réessaie, elle ne sera pas envoyée deux fois."
            else -> erreur = e.message
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Je voudrais parler à quelqu'un")
        Card(Modifier.fillMaxWidth().testTag("parler-urgence")) {
            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text("Si tu es en danger maintenant, appelle d'abord.", style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.error)
                ParlerQuelquun.URGENCE.forEach { (n, l) -> Text("$n : $l") }
            }
        }
        Text(ParlerQuelquun.CONFIDENTIALITE, Modifier.testTag("parler-confidentialite"))
        val r = resultat
        if (r != null) {
            Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("parler-resultat")) {
                Text(r, Modifier.padding(16.dp), style = MaterialTheme.typography.titleMedium)
            }
        }
        MessageErreur(erreur)
        EcritureDiscreteMobile(modele)

        Chargeur("adultes", modele::sessionPerdue, {
            val adultes = runCatching { client.adultesDeConfiance() }.getOrDefault(emptyList())
            val proposes = runCatching { client.destinatairesSuivi() }.getOrDefault(emptyList())
            Lecture(adultes to proposes, false, System.currentTimeMillis())
        }) { (adultes, proposes), _ ->
            Text("À qui veux-tu parler ?", style = MaterialTheme.typography.titleMedium)
            val choix = ParlerQuelquun.destinatairesProposes(adultes.isNotEmpty(), proposes)
            LaunchedEffect(choix) {
                if (choix.none { it.first == destinataire }) choix.firstOrNull()?.let { destinataire = it.first }
            }
            choix.forEach { (code, libelle) ->
                FilterChip(
                    selected = destinataire == code, onClick = { destinataire = code },
                    label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp).testTag("parler-dest-$code"),
                )
            }
            if (destinataire == "adulte_confiance") {
                adultes.forEach { a ->
                    FilterChip(
                        selected = adulte == a.agentId, onClick = { adulte = a.agentId },
                        label = { Text(a.nom) }, modifier = Modifier.heightIn(min = 48.dp).testTag("parler-adulte-${a.agentId}"),
                    )
                }
            }
            val e = ParlerQuelquun.erreur(destinataire, adulte != null, message)
            Row(verticalAlignment = Alignment.CenterVertically) {
                Checkbox(camarade, { camarade = it }, Modifier.testTag("parler-camarade"))
                Text("C'est pour un camarade (pas besoin de donner son nom)")
            }
            OutlinedTextField(
                message, { message = it },
                label = { Text("Un mot, si tu veux (facultatif)") },
                isError = tente && e != null,
                supportingText = { if (tente && e != null) Text(e) },
                minLines = 3,
                modifier = Modifier.fillMaxWidth().testTag("parler-message"),
            )
            Button(
                onClick = {
                    tente = true
                    if (e == null) {
                        val corps = ParlerQuelquun.corps(destinataire, adulte, camarade, message)
                        envoi = true
                        portee.launch {
                            erreur = null
                            try {
                                modele.cles.executer(ParlerQuelquun.intention(corps)) { k -> client.faireDemandeSuivi(corps, k) }
                                resultat = "Ta demande est envoyée. Tu verras ici quand elle sera lue et la réponse."
                                message = ""; camarade = false; tente = false; version++
                            } catch (x: kotlinx.coroutines.CancellationException) {
                                throw x
                            } catch (x: Exception) {
                                gerer(x)
                            } finally {
                                envoi = false
                            }
                        }
                    }
                },
                enabled = !envoi,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("parler-envoyer"),
            ) { Text("Envoyer") }
        }

        Titre("Mes demandes")
        Chargeur("demandes-$version", modele::sessionPerdue, {
            Lecture(ParlerQuelquun.ordonner(client.mesDemandesSuivi()), false, System.currentTimeMillis())
        }) { demandes, _ ->
            if (demandes.isEmpty()) Text("Tu n'as encore rien demandé.", Modifier.testTag("parler-vide"))
            demandes.forEach { d ->
                Column(Modifier.testTag("demande-${d.id}"), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(ParlerQuelquun.titre(d), style = MaterialTheme.typography.titleMedium)
                    Text(ParlerQuelquun.statut(d), color = MaterialTheme.colorScheme.onSurfaceVariant)
                    d.reponses.forEach { Text("« ${it.texte} »", Modifier.padding(start = 8.dp)) }
                    d.rendezVous.forEach { rdv ->
                        Text(ParlerQuelquun.libelleRdv(rdv))
                        if (ParlerQuelquun.repondable(rdv)) {
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Button(onClick = {
                                    portee.launch {
                                        try { modele.cles.executer("suivi-rdv:${rdv.id}:oui") { k -> client.repondreRdvSuivi(rdv.id, true, k) }; version++ } catch (x: kotlinx.coroutines.CancellationException) { throw x } catch (x: Exception) { gerer(x) }
                                    }
                                }, Modifier.heightIn(min = 48.dp).testTag("rdv-oui-${rdv.id}")) { Text("Je confirme") }
                                OutlinedButton(onClick = {
                                    portee.launch {
                                        try { modele.cles.executer("suivi-rdv:${rdv.id}:non") { k -> client.repondreRdvSuivi(rdv.id, false, k) }; version++ } catch (x: kotlinx.coroutines.CancellationException) { throw x } catch (x: Exception) { gerer(x) }
                                    }
                                }, Modifier.heightIn(min = 48.dp).testTag("rdv-non-${rdv.id}")) { Text("Ça ne me convient pas") }
                            }
                        }
                    }
                }
                HorizontalDivider()
            }
        }
    }
}

/** Écran du module (registre). */
val ecranParler = EcranDeclare(MODULE_PARLER) { m, _, _ -> EcranParler(m) }
