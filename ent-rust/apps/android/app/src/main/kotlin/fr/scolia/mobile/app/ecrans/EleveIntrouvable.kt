package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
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
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ClotureRecherche
import fr.scolia.mobile.core.EleveIntrouvable
import fr.scolia.mobile.core.EleveListe
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EtapeSaisie
import fr.scolia.mobile.core.FicheEleve
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.RechercheOuverture
import fr.scolia.mobile.core.cloreRecherche
import fr.scolia.mobile.core.listerEleves
import fr.scolia.mobile.core.noterEtapeRecherche
import fr.scolia.mobile.core.ouvrirRecherche
import fr.scolia.mobile.core.rechercheEleve
import fr.scolia.mobile.core.recherchesEleves
import kotlinx.coroutines.launch

val ecranEleveIntrouvable = EcranDeclare(EleveIntrouvable.MODULE) { m, _, _ -> EcranEleveIntrouvable(m) }

private fun <T> fraiche(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/** Procédure « élève introuvable » (socle 14) : ouvrir depuis un appel ou le portail, suivre les étapes, clore. */
@Composable
fun EcranEleveIntrouvable(modele: AppModele) {
    val client = modele.client!!
    var ouverte by remember { mutableStateOf<String?>(null) }
    var version by remember { mutableStateOf(0) }
    var saisie by remember { mutableStateOf("") }
    var terme by remember { mutableStateOf("") }
    var origine by remember { mutableStateOf("appel") }
    var note by remember { mutableStateOf("") }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    fun agir(intention: String, action: suspend (String) -> String) {
        if (envoi) return
        envoi = true
        portee.launch {
            erreur = null
            try {
                ouverte = modele.cles.executer(intention) { k -> action(k) }
                note = ""
                version++
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                erreur = e.message
            } finally {
                envoi = false
            }
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Élève introuvable")
        MessageErreur(erreur)
        val id = ouverte
        if (id == null) {
            EleveIntrouvable.ORIGINES.forEach { (code, libelle) ->
                OutlinedButton(onClick = { origine = code }, modifier = Modifier.heightIn(min = 48.dp)) { Text((if (origine == code) "✓ " else "") + "Signalé depuis : $libelle") }
            }
            OutlinedTextField(saisie, { saisie = it }, label = { Text("Nom ou prénom") }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("introuvable-recherche"))
            Button(onClick = { if (FicheEleve.termeRecevable(saisie)) terme = saisie.trim() }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Chercher l'élève") }
            if (terme.isNotEmpty()) {
                Chargeur("introuvable-eleves|$terme", modele::sessionPerdue, {
                    fraiche(
                        try {
                            client.listerEleves(terme, 0L)
                        } catch (e: ErreurApi.Interdit) {
                            EleveListe()
                        },
                    )
                }) { l, _ ->
                    l.eleves.forEach { e ->
                        OutlinedButton(
                            onClick = { agir("recherche:${e.id}:$origine") { k -> client.ouvrirRecherche(RechercheOuverture(e.id, origine), k).recherche.id } },
                            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                        ) { Text("Ouvrir la recherche : ${FicheEleve.nomComplet(e)}") }
                    }
                }
            }
            Titre("Recherches")
            Chargeur("introuvable-liste|$version", modele::sessionPerdue, { fraiche(client.recherchesEleves()) }) { l, _ ->
                if (l.isEmpty()) Text("Aucune recherche.")
                l.forEach { r ->
                    OutlinedButton(onClick = { ouverte = r.id }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
                        Text("${r.eleveLabel} · ${r.issue?.let { EleveIntrouvable.libelle(EleveIntrouvable.ISSUES, it) } ?: "En cours"}")
                    }
                }
            }
        } else {
            OutlinedButton(onClick = { ouverte = null }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retour") }
            Chargeur("introuvable-$id|$version", modele::sessionPerdue, { fraiche(client.rechercheEleve(id)) }) { d, _ ->
                Titre(d.recherche.eleveLabel)
                Titre("Dernières traces du jour")
                if (d.lieux.isEmpty()) Text("Aucune trace enregistrée aujourd'hui.")
                d.lieux.forEach { Ligne(it.libelle, it.heure) }
                Titre("Personnes à appeler")
                d.contacts.forEach { Ligne("${it.nom} (${it.relation})", listOfNotNull(it.telephone, it.telephone2).joinToString(" · ")) }
                Titre("Liste de contrôle")
                d.controle.forEach { c -> Ligne(EleveIntrouvable.libelle(EleveIntrouvable.ETAPES, c.code), if (c.faite) "Fait" else "À faire") }
                d.etapes.forEach { e -> Text("${EleveIntrouvable.libelle(EleveIntrouvable.ETAPES, e.code)} ${e.note}") }
                HorizontalDivider()
                if (d.recherche.clotureLe == null) {
                    OutlinedTextField(note, { note = it }, label = { Text("Note, ou compte rendu pour clore") }, modifier = Modifier.fillMaxWidth().testTag("introuvable-note"))
                    EleveIntrouvable.ETAPES.forEach { (code, libelle) ->
                        OutlinedButton(
                            enabled = !envoi,
                            onClick = { agir("etape:$id:$code:$note:$version") { k -> client.noterEtapeRecherche(id, EtapeSaisie(code, note.trim()), k).recherche.id } },
                            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                        ) { Text("Noter : $libelle") }
                    }
                    Text("Clore (compte rendu obligatoire) :")
                    EleveIntrouvable.ISSUES.forEach { (code, libelle) ->
                        Button(
                            enabled = !envoi && note.isNotBlank(),
                            onClick = { agir("cloture:$id:$code") { k -> client.cloreRecherche(id, ClotureRecherche(code, note.trim()), k).recherche.id } },
                            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                        ) { Text(libelle) }
                    }
                } else {
                    Text(d.recherche.compteRendu.orEmpty())
                }
            }
        }
    }
}
