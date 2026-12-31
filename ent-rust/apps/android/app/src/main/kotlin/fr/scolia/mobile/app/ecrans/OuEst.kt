package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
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
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AccidentEleve
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.OuEstEleve
import fr.scolia.mobile.core.chercherEleves
import fr.scolia.mobile.core.changementsAConfirmer
import fr.scolia.mobile.core.confirmerChangement
import fr.scolia.mobile.core.elevesSansCours
import fr.scolia.mobile.core.maintenantEleve
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import java.time.LocalDate

// Socle 10, lot T4 : « où est cet élève », élèves sans cours, et « J'ai vu » d'un changement de dernière minute.

val ecranOuEst = EcranDeclare(OuEstEleve.MODULE) { m, _, _ -> EcranOuEst(m) }

@Composable
fun EcranOuEst(modele: AppModele) {
    var saisie by remember { mutableStateOf("") }
    var terme by remember { mutableStateOf("") }
    var usage by remember { mutableStateOf("recherche") }
    var reponse by remember { mutableStateOf<String?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Où est… ?")
        Text(OuEstEleve.JOURNAL, style = MaterialTheme.typography.bodySmall)
        Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            OuEstEleve.USAGES.forEach { (code, nom) ->
                FilterChip(selected = usage == code, onClick = { usage = code }, label = { Text(nom) })
            }
        }
        OutlinedTextField(saisie, { saisie = it }, label = { Text("Nom de l'élève") }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("ouest-recherche"))
        OutlinedButton(onClick = { terme = saisie.trim(); reponse = null }, enabled = saisie.trim().length >= 2, modifier = Modifier.heightIn(min = 48.dp)) { Text("Chercher") }
        reponse?.let { Text(it, style = MaterialTheme.typography.titleMedium, modifier = Modifier.testTag("ouest-reponse")) }
        MessageErreur(erreur)
        if (terme.isNotEmpty()) Chargeur("ouest-eleves-$terme", modele::sessionPerdue, {
            Lecture(modele.client!!.chercherEleves(terme), false, System.currentTimeMillis())
        }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucun élève trouvé.")
            liste.take(20).forEach { e ->
                Text(
                    AccidentEleve.nomComplet(e),
                    Modifier.fillMaxWidth().clickable(role = Role.Button) {
                        portee.launch {
                            erreur = null
                            try {
                                reponse = "${e.prenom} ${e.nom} : ${OuEstEleve.phrase(modele.client!!.maintenantEleve(e.id, usage))}"
                                terme = ""
                            } catch (x: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (x: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(x.message)
                            } catch (x: CancellationException) {
                                throw x
                            } catch (x: Exception) {
                                erreur = x.message ?: "La recherche n'a pas abouti."
                            }
                        }
                    }.heightIn(min = 48.dp).padding(vertical = 12.dp).testTag("ouest-eleve-${e.id}"),
                )
            }
        }
        SansCours(modele)
    }
}

@Composable
private fun SansCours(modele: AppModele) {
    // Le droit « demain » est plus étroit que « maintenant » (pas l'accueil) : un refus ne montre rien.
    Chargeur("sans-cours", modele::sessionPerdue, {
        val liste = try {
            modele.client!!.elevesSansCours(LocalDate.now().toString())
        } catch (e: ErreurApi.Interdit) {
            null
        }
        Lecture(liste, false, System.currentTimeMillis())
    }) { l, _ ->
        if (l != null) {
            Text("Élèves sans cours aujourd'hui", style = MaterialTheme.typography.titleSmall)
            if (l.isEmpty()) Text(OuEstEleve.AUCUN_SANS_COURS)
            OuEstEleve.plages(l).forEach { (titre, noms) ->
                Card(Modifier.fillMaxWidth()) {
                    Column(Modifier.padding(12.dp)) {
                        Text(titre, style = MaterialTheme.typography.titleSmall)
                        noms.forEach { Text(it) }
                    }
                }
            }
        }
    }
}

/** « J'ai vu » : sans réponse une heure avant le cours, la vie scolaire est alertée. */
@Composable
fun ChangementsAConfirmer(modele: AppModele, surMessage: (String) -> Unit) {
    val portee = rememberCoroutineScope()
    Chargeur("changements-a-confirmer", modele::sessionPerdue, {
        Lecture(modele.client!!.changementsAConfirmer().filter { it.vuLe == null }, false, System.currentTimeMillis())
    }) { l, recharger ->
        l.forEach { c ->
            Card(Modifier.fillMaxWidth().testTag("chg-${c.modificationId}")) {
                Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(OuEstEleve.phraseChangement(c))
                    Button(
                        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("chg-vu-${c.modificationId}"),
                        onClick = {
                            portee.launch {
                                try {
                                    modele.cles.executer("changement-vu:${c.modificationId}", "changement-vu:") { k ->
                                        modele.client!!.confirmerChangement(c.modificationId, k)
                                    }
                                    surMessage("Merci, c'est noté.")
                                    recharger()
                                } catch (e: ErreurApi.NonAuthentifie) {
                                    modele.sessionPerdue()
                                } catch (e: CancellationException) {
                                    throw e
                                } catch (e: Exception) {
                                    surMessage(e.message ?: "L'envoi n'a pas abouti.")
                                }
                            }
                        },
                    ) { Text("J'ai vu") }
                }
            }
        }
    }
}
