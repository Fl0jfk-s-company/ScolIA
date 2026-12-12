package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Fiche élève allégée (socle 2, E10) : JSON tel que le serveur le sérialise, requêtes, minimisation. */
class FicheEleveTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    @Test
    fun la_liste_decode_et_encode_la_recherche() = runTest {
        val s = FauxServeur(mapOf("GET /eleves/liste?q=L%C3%A9a%20D&limite=30&decalage=0" to ReponseHttp(200,
            """{"eleves":[{"id":"e1","prenom":"Léa","nom":"Durand","classe":"5A","statut":"actif"},{"id":"e2","prenom":"Hugo","nom":"Martin","classe":null,"statut":"sorti"}],
               "total":2,"decalage":0,"limite":30,"tronque":false,"portee":"perimetre","classes":["5A"],"champ_futur":1}""")))
        val l = client(s).listerEleves(" Léa D ")
        assertEquals(2, l.eleves.size)
        assertEquals("Léa Durand", FicheEleve.nomComplet(l.eleves[0]))
        assertNull(l.eleves[1].classe)
        assertEquals("Sorti", FicheEleve.libelleStatut(l.eleves[1].statut))
        assertEquals("2 élèves", FicheEleve.resume(l))
        assertFalse(FicheEleve.encore(l))
    }

    @Test
    fun la_fiche_ne_porte_aucun_identifiant_ni_etat_civil() = runTest {
        val s = FauxServeur(mapOf("GET /eleves/e1" to ReponseHttp(200,
            """{"id":"e1","nom":"Durand","prenom":"Léa","ine":"123456789AB","sexe":"F","date_naissance":"2012-03-04","numero_badge":"B-9",
               "redoublant":false,"status":"actif","classe":"5A","regime":"demi-pensionnaire","mef":"10010012110","site":"Collège",
               "date_entree":"2023-09-01","masques":[]}""")))
        val f = client(s).ficheEleve("e1")
        assertEquals("5A", f.classe)
        assertEquals("demi-pensionnaire", f.regime)
        // Minimisation : le type n'a pas de champ pour ces données, elles ne peuvent ni s'afficher ni se copier.
        val champs = EleveAllege::class.java.declaredFields.map { it.name }.toSet()
        for (interdit in listOf("ine", "sexe", "dateNaissance", "numeroBadge", "dateEntree", "dateSortie", "mef", "redoublant")) {
            assertFalse(interdit in champs, "$interdit ne doit pas être décodé")
        }
    }

    @Test
    fun la_synthese_ordonne_les_pastilles_alerte_d_abord() = runTest {
        val s = FauxServeur(mapOf("GET /eleves/e1/synthese" to ReponseHttp(200,
            """{"eleve_id":"e1","pastilles":[
                {"code":"mobilite","domaine":"x","libelle":"Mobilité","icone":"i","gravite":"information","valeur_code":"sortie"},
                {"code":"pai","domaine":"sante","libelle":"PAI en cours","icone":"i","gravite":"alerte","valeur_date":"2027-06-30","du":"2026-09-01"}],
               "tuiles":[{"domaine":"sante","libelle":"Santé","rang":1,"etat":"masquee","raison":"droit_manquant","pastilles":[]}]}""")))
        val p = client(s).syntheseEleve("e1").pastilles
        val o = FicheEleve.ordonnees(p)
        assertEquals(listOf("pai", "mobilite"), o.map { it.code })
        assertEquals("jusqu'au 30/06/2027", FicheEleve.echeance(o[0]) { j -> j.split('-').reversed().joinToString("/") })
        assertNull(FicheEleve.echeance(o[1]) { it })
        assertEquals("Alerte", FicheEleve.libelleGravite(o[0].gravite))
        assertEquals("autre", FicheEleve.libelleGravite("autre"))
    }

    @Test
    fun la_recherche_exige_deux_caracteres_ou_rien() {
        assertTrue(FicheEleve.termeRecevable(""))
        assertTrue(FicheEleve.termeRecevable("   "))
        assertFalse(FicheEleve.termeRecevable("a"))
        assertFalse(FicheEleve.termeRecevable(" a "))
        assertTrue(FicheEleve.termeRecevable("Lé"))
    }

    @Test
    fun la_pagination_se_lit_dans_le_resume() {
        val l = EleveListe(eleves = List(30) { EleveLigne("e$it", "P", "N") }, total = 75, decalage = 0, limite = 30)
        assertTrue(FicheEleve.encore(l))
        assertEquals("30 sur 75 : précisez la recherche ou chargez la suite.", FicheEleve.resume(l))
        val derniere = l.copy(decalage = 60, eleves = List(15) { EleveLigne("f$it", "P", "N") })
        assertFalse(FicheEleve.encore(derniere))
        assertEquals("75 élèves", FicheEleve.resume(derniere))
        assertEquals("Aucun élève.", FicheEleve.resume(EleveListe()))
    }
}
